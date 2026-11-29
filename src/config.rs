//! Runtime configuration, resolved from environment variables with sane local defaults.
//!
//! Defaults target the machine this was built for (llama.cpp CUDA build +
//! Qwen2.5-3B-Instruct Q4_K_M). Everything is overridable via env vars.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    /// Address the web server binds to. Defaults to loopback only (secure by default).
    pub bind_host: String,
    pub bind_port: u16,
    /// Path to the llama.cpp `llama-server` binary.
    pub llama_bin: PathBuf,
    /// Path to the GGUF model file.
    pub model_path: PathBuf,
    /// Port for the llama-server OpenAI-compatible API (loopback only).
    pub llama_port: u16,
    /// GPU layers to offload (999 = everything that fits).
    pub n_gpu_layers: u32,
    /// Context window for llama-server.
    pub ctx_size: u32,
    /// SQLite database file.
    pub db_path: PathBuf,
    /// Directory for generated export files.
    pub export_dir: PathBuf,
    /// Max upload size for imports (bytes).
    pub max_import_bytes: usize,
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

impl Config {
    pub fn load() -> Self {
        // Project root = the crate directory at build time, with env override so
        // release deployments can relocate.
        let root = std::env::var("GAMMA_ROOT")
            .ok()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));

        let model_default = root.join("../models/qwen2.5-3b-instruct-q4_k_m.gguf");
        let model_path = std::env::var("GAMMA_MODEL")
            .ok()
            .map(PathBuf::from)
            .unwrap_or(model_default);

        let llama_bin = std::env::var("GAMMA_LLAMA_BIN")
            .ok()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/home/samarth/prism-llama/build/bin/llama-server"));

        Config {
            bind_host: env_or("GAMMA_BIND", "127.0.0.1"),
            bind_port: env_or("GAMMA_PORT", "8787").parse().unwrap_or(8787),
            llama_bin,
            model_path,
            llama_port: env_or("GAMMA_LLAMA_PORT", "8801").parse().unwrap_or(8801),
            n_gpu_layers: env_or("GAMMA_NGL", "999").parse().unwrap_or(999),
            ctx_size: env_or("GAMMA_CTX", "8192").parse().unwrap_or(8192),
            db_path: std::env::var("GAMMA_DB")
                .ok()
                .map(PathBuf::from)
                .unwrap_or_else(|| root.join("data/gamma.db")),
            export_dir: std::env::var("GAMMA_EXPORT_DIR")
                .ok()
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("gammalocal-exports")),
            max_import_bytes: env_or("GAMMA_MAX_IMPORT_MB", "25").parse::<usize>().unwrap_or(25) * 1024 * 1024,
        }
    }

    pub fn llama_base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.llama_port)
    }
}
