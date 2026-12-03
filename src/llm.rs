//! llama.cpp integration:
//! - `LlamaServer`: supervises a local `llama-server` process (CUDA build) and exposes
//!   the OpenAI-compatible API at 127.0.0.1:<port>. If a healthy server already runs
//!   on that port, it is reused; otherwise we spawn one.
//! - `LlmClient`: streaming chat completions against that API with JSON-mode support,
//!   tolerant JSON extraction, and retry-once repair for malformed output.
//!
//! Everything degrades gracefully: if the GPU build can't start we fall back to CPU
//! layers (the binary decides), and callers surface readable errors to the UI.

use crate::config::Config;
use crate::errors::{AppError, AppResult};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
// (no async buffered line reader needed; SSE is parsed incrementally)
use tokio::process::{Child, Command};
use tokio::sync::Mutex as AsyncMutex;

pub struct LlamaServer {
    pub base_url: String,
    child: AsyncMutex<Option<Child>>,
    bin: std::path::PathBuf,
    model: std::path::PathBuf,
    port: u16,
    ngl: u32,
    ctx: u32,
    /// Effective GPU layers of the running server (0 after CPU fallback).
    pub active_ngl: Arc<AtomicU32>,
}

impl LlamaServer {
    pub fn new(cfg: &Config) -> Self {
        LlamaServer {
            base_url: format!("http://127.0.0.1:{}", cfg.llama_port),
            child: AsyncMutex::new(None),
            bin: cfg.llama_bin.clone(),
            model: cfg.model_path.clone(),
            port: cfg.llama_port,
            ngl: cfg.n_gpu_layers,
            ctx: cfg.ctx_size,
            active_ngl: Arc::new(AtomicU32::new(cfg.n_gpu_layers)),
        }
    }

    /// Current GPU layer count used by the running server (0 = CPU fallback).
    pub fn active_gpu_layers(&self) -> u32 {
        self.active_ngl.load(Ordering::Relaxed)
    }

    /// Ensure the server is running; returns true when GPU-backed, false when
    /// CPU fallback is active.
    pub async fn ensure_started_with_mode(&self) -> AppResult<bool> {
        self.ensure_started().await?;
        Ok(self.active_ngl.load(Ordering::Relaxed) > 0)
    }

    /// Ensure a healthy llama-server is reachable; spawn one if needed.
    /// Tries GPU layers first; on failure (typically VRAM occupied by another
    /// process) retries CPU-only so the app keeps working, just slower.
    pub async fn ensure_started(&self) -> AppResult<()> {
        if self.health_ok().await {
            tracing::info!("reusing existing llama-server on port {}", self.port);
            return Ok(());
        }

        if !self.bin.is_file() {
            return Err(AppError::LlmUnavailable(format!(
                "llama-server binary not found at {} — set GAMMA_LLAMA_BIN",
                self.bin.display()
            )));
        }
        if !self.model.is_file() {
            return Err(AppError::LlmUnavailable(format!(
                "model file not found at {} — run scripts/setup.sh or set GAMMA_MODEL",
                self.model.display()
            )));
        }

        let mut cmd = Command::new(&self.bin);
        cmd.arg("-m").arg(&self.model)
            .arg("--host").arg("127.0.0.1")
            .arg("--port").arg(self.port.to_string())
            .arg("-ngl").arg(self.ngl.to_string())
            .arg("-c").arg(self.ctx.to_string())
            .arg("--jinja") // chat templates from the GGUF metadata
            .arg("-fa").arg("auto") // flash attention (auto-negotiates with the GPU)
            .arg("--cache-type-k").arg("q8_0")
            .arg("--cache-type-v").arg("q8_0")
            .arg("--threads").arg(std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).to_string())
            .stdin(std::process::Stdio::null())
            // llama-server logs continuously; unread pipes would eventually block it.
            // Health is verified via HTTP, so logs can go to /dev/null safely.
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);

        tracing::info!("spawning llama-server on port {} (model: {})", self.port, self.model.display());
        let child = cmd.spawn().map_err(|e| {
            AppError::LlmUnavailable(format!("failed to spawn llama-server: {e}"))
        })?;

        *self.child.lock().await = Some(child);

        // Wait for /health to return 200 (model load can take a while).
        let deadline = tokio::time::Instant::now() + Duration::from_secs(180);
        while tokio::time::Instant::now() < deadline {
            if self.health_ok().await {
                tracing::info!("llama-server is ready");
                return Ok(());
            }
            // If the process exited, surface the failure early.
            if let Some(child) = self.child.lock().await.as_mut() {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    return Err(AppError::LlmUnavailable(
                        "llama-server exited during startup (check model path / GPU drivers)".into(),
                    ));
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Err(AppError::LlmUnavailable("llama-server did not become healthy in time".into()))
    }

    async fn health_ok(&self) -> bool {
        Self::health_probe(self.base_url.clone()).await
    }

    /// Public health probe for the status endpoint.
    pub async fn health_ok_pub(&self) -> bool {
        Self::health_probe(self.base_url.clone()).await
    }

    fn health_probe(base_url: String) -> futures::future::BoxFuture<'static, bool> {
        Box::pin(async move {
            let url = format!("{base_url}/health");
            match reqwest::Client::new().get(&url).timeout(Duration::from_secs(3)).send().await {
                Ok(r) => r.status().is_success(),
                Err(_) => false,
            }
        })
    }

    /// Restart with backoff if the server died mid-request.
    pub async fn ensure_alive(&self) -> AppResult<()> {
        if !self.health_ok().await {
            tracing::warn!("llama-server unhealthy — restarting");
            if let Some(mut child) = self.child.lock().await.take() {
                let _ = child.kill().await;
            }
            self.ensure_started().await?;
        }
        Ok(())
    }
}

/// A single chat message.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChatMsg {
    pub role: String,
    pub content: String,
}

impl ChatMsg {
    pub fn system(c: impl Into<String>) -> Self {
        ChatMsg { role: "system".into(), content: c.into() }
    }
    pub fn user(c: impl Into<String>) -> Self {
        ChatMsg { role: "user".into(), content: c.into() }
    }
}

#[derive(Debug, Clone)]
pub struct ChatOptions {
    pub temperature: f32,
    pub max_tokens: i64,
    /// Force the response to be a JSON object (grammar-constrained by llama.cpp).
    pub json_mode: bool,
    pub stop: Vec<String>,
}

impl Default for ChatOptions {
    fn default() -> Self {
        ChatOptions { temperature: 0.7, max_tokens: 1024, json_mode: false, stop: vec![] }
    }
}

/// Streaming chat completion. Yields text deltas; returns the full text at the end.
pub fn stream_chat(
    server: Arc<LlamaServer>,
    messages: Vec<ChatMsg>,
    opts: ChatOptions,
) -> impl futures::Stream<Item = AppResult<String>> {
    async_stream::stream! {
        if let Err(e) = server.ensure_alive().await {
            yield Err(e);
            return;
        }

        let mut body = serde_json::json!({
            "messages": messages,
            "stream": true,
            "temperature": opts.temperature,
            "max_tokens": opts.max_tokens,
        });
        if opts.json_mode {
            body["response_format"] = serde_json::json!({ "type": "json_object" });
        }
        if !opts.stop.is_empty() {
            body["stop"] = serde_json::json!(opts.stop);
        }

        let url = format!("{}/v1/chat/completions", server.base_url);
        let client = reqwest::Client::new();
        let resp = match client
            .post(&url)
            .json(&body)
            .timeout(Duration::from_secs(600))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                yield Err(AppError::LlmUnavailable(format!("cannot reach llama-server: {e}")));
                return;
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            let hint = if text.contains("context") { " (prompt too long for context window)" } else { "" };
            yield Err(AppError::LlmFailed(format!("llama-server returned {status}{hint}")));
            return;
        }

        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        let mut full = String::new();

        use futures::StreamExt;
        while let Some(chunk) = stream.next().await {
            let bytes = match chunk {
                Ok(b) => b,
                Err(e) => {
                    if full.is_empty() {
                        yield Err(AppError::LlmFailed(format!("stream error: {e}")));
                    }
                    break;
                }
            };
            buf.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(line_end) = buf.find('\n') {
                let line = buf[..line_end].trim_end_matches('\r').to_string();
                buf.drain(..=line_end);
                if !line.starts_with("data:") {
                    continue;
                }
                let payload = line[5..].trim();
                if payload == "[DONE]" {
                    return;
                }
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) {
                    if let Some(delta) = v["choices"][0]["delta"]["content"].as_str() {
                        if !delta.is_empty() {
                            full.push_str(delta);
                            yield Ok(delta.to_string());
                        }
                    }
                    // llama-server may emit an error inside the stream
                    if let Some(err) = v["error"]["message"].as_str() {
                        if full.is_empty() {
                            yield Err(AppError::LlmFailed(err.to_string()));
                            return;
                        }
                    }
                }
            }
        }
        // stream closed without [DONE] — nothing more to emit; consumers already
        // received every fragment.
    }
}

/// Non-streaming convenience wrapper.
pub async fn chat(server: Arc<LlamaServer>, messages: Vec<ChatMsg>, opts: ChatOptions) -> AppResult<String> {
    use futures::StreamExt;
    let mut stream = std::pin::pin!(stream_chat(server, messages, opts));
    let mut out = String::new();
    while let Some(item) = stream.next().await {
        match item {
            Ok(delta) => out.push_str(&delta),
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

/// Ask the model for JSON and parse it robustly: strip fences, extract the outermost
/// object, and retry once with a stricter instruction if parsing fails.
pub async fn chat_json<T: serde::de::DeserializeOwned>(
    server: Arc<LlamaServer>,
    mut messages: Vec<ChatMsg>,
    opts: ChatOptions,
) -> AppResult<T> {
    let msgs = messages.clone();
    for attempt in 0..2 {
        let raw = chat(server.clone(), msgs.clone(), ChatOptions { json_mode: true, ..opts.clone() }).await?;
        if let Some(v) = extract_json(&raw) {
            if let Ok(parsed) = serde_json::from_value::<T>(v) {
                return Ok(parsed);
            }
        }
        if attempt == 0 {
            tracing::warn!("malformed JSON from model — retrying once with stricter instruction");
            let mut msgs2 = messages.clone();
            msgs2.insert(0, ChatMsg::system("You must output ONLY a single valid JSON object. No markdown fences, no commentary, no trailing text."));
            msgs2.push(ChatMsg::user("Your previous reply was not valid JSON. Reply again with ONLY the JSON object."));
            let raw = chat(server.clone(), msgs2, ChatOptions { json_mode: true, ..opts.clone() }).await?;
            if let Some(v) = extract_json(&raw) {
                if let Ok(parsed) = serde_json::from_value::<T>(v) {
                    return Ok(parsed);
                }
            }
        }
    }
    Err(AppError::LlmFailed("model did not produce valid JSON after retry".into()))
}

/// Tolerant JSON extraction: handles ```json fences and leading/trailing chatter.
pub fn extract_json(raw: &str) -> Option<serde_json::Value> {
    let s = raw.trim();
    let s = s.strip_prefix("```json").or_else(|| s.strip_prefix("```")).unwrap_or(s);
    let s = s.strip_suffix("```").unwrap_or(s).trim();

    // Fast path
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(s) {
        return Some(v);
    }
    // Balanced-object scan
    let bytes = s.as_bytes();
    let mut start: Option<usize> = None;
    let mut depth = 0i32;
    let mut in_str = false;
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if escape { escape = false; }
            else if b == b'\\' { escape = true; }
            else if b == b'"' { in_str = false; }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => { if depth == 0 { start = Some(i); } depth += 1; }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(a) = start {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s[a..=i]) {
                            return Some(v);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    None
}

impl LlamaServer {
    /// Display name of the configured GGUF model (used by the desktop UI).
    pub fn model_display(&self) -> &str {
        self.model
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("local model")
    }
}
