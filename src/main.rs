//! GammaLocal — AI presentations, documents & webpages. 100% local, powered by llama.cpp.
//!
//! Startup sequence: load config → open SQLite → assemble router → ensure the
//! local llama-server is running (spawn if needed) → serve. The web UI is
//! available immediately; AI endpoints report "warming up" until the model loads.

mod config;
mod db;
mod errors;
mod exec;
mod llm;
mod markdown;
mod models;
mod office;
mod prompts;
mod routes;
mod ssrf;
mod svg_san;
mod themes;

use routes::AppState;
use std::sync::Arc;
use tokio::sync::Semaphore;

#[tokio::main]
async fn main() {
    // Observability first
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,tower_http=warn")),
        )
        .init();

    let cfg = Arc::new(config::Config::load());

    // Data layer
    let db = match db::Db::open(&cfg.db_path) {
        Ok(d) => Arc::new(d),
        Err(e) => {
            tracing::error!("cannot open database at {}: {e}", cfg.db_path.display());
            std::process::exit(1);
        }
    };

    // AI backend (llama.cpp server) — started in the background so the UI
    // comes up immediately even while the model is still loading.
    let llama = Arc::new(llm::LlamaServer::new(&cfg));
    {
        let llama = llama.clone();
        tokio::spawn(async move {
            if let Err(e) = llama.ensure_started().await {
                tracing::error!("llama-server startup failed: {e}");
                tracing::error!("AI features are unavailable until this is fixed; the rest of the app still works.");
            }
        });
    }

    let state = AppState {
        cfg: cfg.clone(),
        db,
        llama,
        ai_sem: Arc::new(Semaphore::new(1)),
    };

    let app = routes::router(state);

    let addr = format!("{}:{}", cfg.bind_host, cfg.bind_port);
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("cannot bind {addr}: {e}");
            std::process::exit(1);
        }
    };

    tracing::info!("──────────────────────────────────────────────────");
    tracing::info!("  GammaLocal is running at http://{addr}");
    tracing::info!("  model: {} (ctx {})", cfg.model_path.display(), cfg.ctx_size);
    tracing::info!("  database: {}", cfg.db_path.display());
    tracing::info!("  bound to loopback only by default — keep it that way");
    tracing::info!("──────────────────────────────────────────────────");

    // Graceful shutdown: finish in-flight requests, kill llama-server (kill_on_drop).
    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
        tracing::info!("shutting down…");
    };

    if let Err(e) = axum::serve(listener, app).with_graceful_shutdown(shutdown).await {
        tracing::error!("server error: {e}");
        std::process::exit(1);
    }
}
