//! Central error type — every failure path returns a clean, user-readable error.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("not found: {0}")]
    NotFound(String),

    #[error("bad request: {0}")]
    BadRequest(String),

    #[error("AI backend unavailable: {0}")]
    LlmUnavailable(String),

    #[error("AI generation failed: {0}")]
    LlmFailed(String),

    #[error("document tool unavailable: {0}")]
    ToolMissing(String),

    #[error("document operation failed: {0}")]
    Office(String),

    #[error("import failed: {0}")]
    Import(String),

    #[error("blocked: {0}")]
    Blocked(String),

    #[error("storage error: {0}")]
    Db(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            AppError::LlmUnavailable(_) => (StatusCode::SERVICE_UNAVAILABLE, "llm_unavailable"),
            AppError::LlmFailed(_) => (StatusCode::BAD_GATEWAY, "llm_failed"),
            AppError::ToolMissing(_) => (StatusCode::NOT_IMPLEMENTED, "tool_missing"),
            AppError::Office(_) => (StatusCode::INTERNAL_SERVER_ERROR, "office_failed"),
            AppError::Import(_) => (StatusCode::UNPROCESSABLE_ENTITY, "import_failed"),
            AppError::Blocked(_) => (StatusCode::FORBIDDEN, "blocked"),
            AppError::Db(_) => (StatusCode::INTERNAL_SERVER_ERROR, "storage"),
            AppError::Io(_) => (StatusCode::INTERNAL_SERVER_ERROR, "io"),
        };
        tracing::warn!(%self, %code, "request failed");
        (
            status,
            axum::Json(json!({ "error": code, "message": self.to_string() })),
        )
            .into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;
