//! GammaLocal web server binary.
//!
//! Shares the exact same engine as the native desktop app (`gammalocal-app`):
//! llama.cpp supervision, SQLite persistence, exports, and share pages.

//! Web server binary.

mod routes;

// Re-export the library's modules under the crate root so the route modules can
// keep referring to them as `crate::db`, `crate::models`, etc.
use gammalocal_lib::{config, db, errors, llm, markdown, models, office, prompts, ssrf, svg_san, themes};

use config::Config;
use db::Db;
use llm::LlamaServer;
use routes::AppState;
use std::sync::Arc;
use tokio::sync::Semaphore;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info,tower_http=warn")),
        )
        .init();

    let cfg = Arc::new(Config::load());

    let db = match Db::open(&cfg.db_path) {
        Ok(d) => Arc::new(d),
        Err(e) => {
            tracing::error!("cannot open database at {}: {e}", cfg.db_path.display());
            std::process::exit(1);
        }
    };

    let llama = Arc::new(LlamaServer::new(&cfg));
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
    tracing::info!("  GammaLocal web UI at http://{addr}");
    tracing::info!("  model: {} (ctx {})", cfg.model_path.display(), cfg.ctx_size);
    tracing::info!("  database: {}", cfg.db_path.display());
    tracing::info!("──────────────────────────────────────────────────");

    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
        tracing::info!("shutting down…");
    };

    if let Err(e) = axum::serve(listener, app).with_graceful_shutdown(shutdown).await {
        tracing::error!("server error: {e}");
        std::process::exit(1);
    }
}
