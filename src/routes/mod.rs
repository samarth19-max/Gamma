//! HTTP layer: router assembly + shared state.

pub mod docs;
pub mod generate;
pub mod io;
pub mod share;

use crate::config::Config;
use crate::db::Db;
use crate::llm::LlamaServer;
use axum::extract::State;
use axum::routing::{get, post};
use axum::Router;
use std::sync::Arc;
use tokio::sync::Semaphore;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub db: Arc<Db>,
    pub llama: Arc<LlamaServer>,
    /// One AI generation at a time — protects the small GPU from request pileups.
    pub ai_sem: Arc<Semaphore>,
}

pub fn router(state: AppState) -> Router {
    let ui_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");

    Router::new()
        // documents
        .route("/api/docs", get(docs::list).post(docs::create))
        .route("/api/docs/search", get(docs::search))
        .route("/api/docs/{id}", get(docs::get_one).patch(docs::update).delete(docs::delete_soft))
        .route("/api/docs/{id}/restore", post(docs::restore))
        .route("/api/docs/{id}/purge", post(docs::purge))
        .route("/api/docs/{id}/share", post(docs::set_share))
        .route("/api/docs/{id}/analytics", get(docs::analytics))
        .route("/api/docs/{id}/export/{format}", get(io::export_doc))
        .route("/api/import", post(io::import_file))
        .route("/api/import/url", post(io::import_url))
        .route("/api/templates", get(docs::templates))
        // AI (SSE streaming)
        .route("/api/ai/outline", post(generate::outline))
        .route("/api/ai/cards", post(generate::cards))
        .route("/api/ai/rewrite", post(generate::rewrite))
        .route("/api/ai/continue", post(generate::continue_writing))
        .route("/api/ai/chat", post(generate::chat))
        .route("/api/ai/visual", post(generate::visual))
        .route("/api/ai/status", get(generate::status))
        // public share pages + analytics beacon
        .route("/s/{slug}", get(share::shared_page))
        .route("/s/{slug}/api", get(share::shared_api))
        .route("/s/{slug}/view", post(share::track_view))
        .route("/s/{slug}/card-view", post(share::track_card_view))
        // static UI
        .fallback_service(axum::routing::get(static_ui))
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .layer(
            tower_http::set_header::SetResponseHeaderLayer::overriding(
                axum::http::header::X_CONTENT_TYPE_OPTIONS,
                axum::http::HeaderValue::from_static("nosniff"),
            ),
        )
        .with_state(state)
}

async fn static_ui(uri: axum::http::Uri) -> axum::response::Response {
    use axum::response::IntoResponse;
    let path = uri.path().trim_start_matches('/');
    let rel = if path.is_empty() { "index.html" } else { path };
    // Prevent path traversal: resolve and require the result to stay under ui/.
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
    let full = base.join(rel);
    let safe = matches!(full.canonicalize(), Ok(p) if p.starts_with(base.canonicalize().unwrap_or_default()));

    if !safe {
        // SPA fallback: unknown non-file routes render the app shell.
        if !rel.contains('.') {
            return serve_file(&base.join("index.html")).await.into_response();
        }
        return (axum::http::StatusCode::NOT_FOUND, "not found").into_response();
    }
    serve_file(&full).await.into_response()
}

async fn serve_file(path: &std::path::Path) -> axum::response::Response {
    use axum::http::header::CONTENT_TYPE;
    use axum::response::IntoResponse;
    match tokio::fs::read(path).await {
        Ok(bytes) => {
            let mime = match path.extension().and_then(|e| e.to_str()) {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "application/javascript; charset=utf-8",
                Some("css") => "text/css; charset=utf-8",
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                Some("ico") => "image/x-icon",
                Some("json") => "application/json",
                Some("woff2") => "font/woff2",
                _ => "application/octet-stream",
            };
            (
                axum::http::StatusCode::OK,
                [(CONTENT_TYPE, mime), (axum::http::header::CACHE_CONTROL, "no-cache")],
                bytes,
            )
                .into_response()
        }
        Err(_) => (axum::http::StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

/// Helper for handlers: extract State as tuple-friendly.
pub type St = State<AppState>;
