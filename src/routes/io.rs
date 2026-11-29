//! Import (file upload + SSRF-guarded URL) and export (download) endpoints.

use crate::errors::{AppError, AppResult};
use crate::office::{ExportFormat, ImportedDoc};
use crate::routes::St;
use axum::extract::{Multipart, Path, State};
use axum::response::IntoResponse;
use axum::Json;
use serde::Deserialize;
use serde_json::json;

/// POST /api/import — multipart file upload → new document.
pub async fn import_file(State(state): St, mut multipart: Multipart) -> AppResult<impl IntoResponse> {
    let mut result: Option<ImportedDoc> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("upload error: {e}")))?
    {
        if let Some(filename) = field.file_name().map(|s| s.to_string()) {
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("read error: {e}")))?;
            if bytes.len() > state.cfg.max_import_bytes {
                return Err(AppError::BadRequest("file too large".into()));
            }
            if bytes.is_empty() {
                continue;
            }
            result = Some(crate::office::import_file(&state.cfg, &filename, &bytes)?);
        }
    }

    let imported = result.ok_or_else(|| AppError::BadRequest("no file provided (field name: 'file')".into()))?;

    // Persist as a new document.
    let id = uuid::Uuid::new_v4().to_string();
    let meta = json!({ "card_count": imported.document.cards.len(), "imported": true });
    let row = state.db.insert_doc(
        &id,
        &imported.title.chars().take(200).collect::<String>(),
        &imported.kind,
        "aurora",
        &imported.document,
        &meta,
    )?;
    Ok(Json(json!({
        "id": row.id,
        "title": row.title,
        "kind": row.kind,
        "cards": imported.document.cards.len(),
    })))
}

/// POST /api/import/url — fetch a web page (SSRF-guarded) → new document.
#[derive(Deserialize)]
pub struct UrlReq {
    pub url: String,
    #[serde(default)]
    pub kind: Option<String>,
}

pub async fn import_url(State(state): St, Json(req): Json<UrlReq>) -> AppResult<impl IntoResponse> {
    let (page_url, _pinned) = crate::ssrf::validate_url(&req.url)?;
    let (html, content_type) = crate::ssrf::guarded_fetch(page_url.as_str()).await?;

    let text = if content_type.contains("text/plain") {
        String::from_utf8_lossy(html.as_bytes()).into_owned()
    } else if content_type.contains("text/html") || content_type.contains("xml") || content_type.is_empty() {
        crate::ssrf::html_to_text(&html)
    } else {
        return Err(AppError::Import(format!("unsupported content type '{content_type}'")));
    };

    if text.trim().len() < 20 {
        return Err(AppError::Import("page contained no readable text".into()));
    }

    let kind = req.kind.unwrap_or_else(|| "webpage".into());
    let imported = crate::office::import_from_text(&text, &kind);
    let title = if imported.title == "Imported document" {
        page_url.host_str().unwrap_or("Web page").to_string()
    } else {
        imported.title
    };

    let id = uuid::Uuid::new_v4().to_string();
    let meta = json!({ "card_count": imported.document.cards.len(), "imported_from": req.url });
    let row = state.db.insert_doc(&id, &title[..title.len().min(200)], &imported.kind, "aurora", &imported.document, &meta)?;
    Ok(Json(json!({ "id": row.id, "title": row.title, "cards": imported.document.cards.len() })))
}

/// GET /api/docs/:id/export/:format — stream the exported file as a download.
pub async fn export_doc(
    State(state): St,
    Path((id, format)): Path<(String, String)>,
) -> AppResult<impl IntoResponse> {
    let fmt = ExportFormat::parse(&format)?;
    let row = state.db.get_doc(&id)?;
    let doc: crate::models::Document = serde_json::from_str(&row.data).unwrap_or(crate::models::Document {
        subtitle: String::new(),
        cards: vec![],
        visual_style: "illustration".into(),
    });

    let exported = tokio::task::spawn_blocking(move || {
        crate::office::export(&state.cfg, &row.title, &row.kind, &row.theme, &doc, fmt)
    })
    .await
    .map_err(|e| AppError::Office(format!("export task failed: {e}")))??;

    // Track the export for analytics (best-effort).
    let _ = state.db.track_event(&id, "export", "owner");

    let bytes = tokio::fs::read(&exported.path)
        .await
        .map_err(AppError::Io)?;
    let fname = exported
        .path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("export.{}", fmt.ext()));

    let headers = [
        (axum::http::header::CONTENT_TYPE, fmt.mime().to_string()),
        (
            axum::http::header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", fname.replace('"', "")),
        ),
    ];
    Ok((headers, bytes))
}
