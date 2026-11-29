//! Document CRUD, trash, share toggles, analytics and template seeds.

use crate::db::DocPatch;
use crate::errors::{AppError, AppResult};
use crate::models::{Document, KIND_DOCUMENT, KIND_PRESENTATION, KIND_WEBPAGE};
use crate::routes::St;
use axum::extract::{Path, Query, State};
use axum::response::IntoResponse;
use axum::Json;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, Default)]
pub struct ListQuery {
    #[serde(default)]
    pub trash: Option<bool>,
    #[serde(default)]
    pub q: Option<String>,
}

pub async fn list(State(state): St, Query(q): Query<ListQuery>) -> AppResult<impl IntoResponse> {
    let rows = match q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(query) => state.db.search_docs(query)?,
        None => state.db.list_docs(q.trash.unwrap_or(false))?,
    };
    let docs: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            let meta: serde_json::Value = serde_json::from_str(&r.meta).unwrap_or(json!({}));
            json!({
                "id": r.id,
                "title": r.title,
                "kind": r.kind,
                "theme": r.theme,
                "created_at": r.created_at,
                "updated_at": r.updated_at,
                "share_slug": r.share_slug,
                "share_enabled": r.share_enabled,
                "card_count": meta["card_count"].as_u64().unwrap_or(0),
            })
        })
        .collect();
    Ok(Json(json!({ "docs": docs })))
}

pub async fn search(State(state): St, Query(q): Query<ListQuery>) -> AppResult<impl IntoResponse> {
    let query = q.q.unwrap_or_default();
    if query.len() > 200 {
        return Err(AppError::BadRequest("query too long".into()));
    }
    let rows = state.db.search_docs(&query)?;
    let docs: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.id, "title": r.title, "kind": r.kind, "theme": r.theme,
                "updated_at": r.updated_at, "share_enabled": r.share_enabled, "share_slug": r.share_slug,
            })
        })
        .collect();
    Ok(Json(json!({ "docs": docs })))
}

#[derive(Deserialize)]
pub struct CreateReq {
    pub title: Option<String>,
    pub kind: Option<String>,
    pub theme: Option<String>,
    #[serde(default)]
    pub subtitle: String,
}

pub async fn create(State(state): St, Json(req): Json<CreateReq>) -> AppResult<impl IntoResponse> {
    let kind = req.kind.unwrap_or_else(|| KIND_PRESENTATION.into());
    if !matches!(kind.as_str(), KIND_PRESENTATION | KIND_DOCUMENT | KIND_WEBPAGE) {
        return Err(AppError::BadRequest(format!("invalid kind '{kind}'")));
    }
    let title = req.title.unwrap_or_else(|| "Untitled".into());
    if title.len() > 300 {
        return Err(AppError::BadRequest("title too long".into()));
    }
    let theme = req.theme.unwrap_or_else(|| "aurora".into());

    let doc = Document {
        subtitle: req.subtitle,
        cards: vec![],
        visual_style: "illustration".into(),
    };
    let meta = json!({ "card_count": 0, "gen_prompt": "" });
    let id = uuid::Uuid::new_v4().to_string();
    let row = state.db.insert_doc(&id, &title, &kind, &theme, &doc, &meta)?;
    Ok(Json(json!({ "id": row.id, "title": row.title, "kind": row.kind, "theme": row.theme })))
}

pub async fn get_one(State(state): St, Path(id): Path<String>) -> AppResult<impl IntoResponse> {
    let row = state.db.get_doc(&id)?;
    let data: Document = serde_json::from_str(&row.data).unwrap_or_else(|_| Document {
        subtitle: String::new(),
        cards: vec![],
        visual_style: "illustration".into(),
    });
    let meta: serde_json::Value = serde_json::from_str(&row.meta).unwrap_or(json!({}));
    Ok(Json(json!({
        "id": row.id,
        "title": row.title,
        "kind": row.kind,
        "theme": row.theme,
        "created_at": row.created_at,
        "updated_at": row.updated_at,
        "share_slug": row.share_slug,
        "share_enabled": row.share_enabled,
        "meta": meta,
        "document": data,
    })))
}

pub async fn update(
    State(state): St,
    Path(id): Path<String>,
    Json(patch): Json<DocPatch>,
) -> AppResult<impl IntoResponse> {
    if let Some(t) = &patch.title {
        if t.len() > 300 {
            return Err(AppError::BadRequest("title too long".into()));
        }
    }
    if let Some(k) = &patch.kind {
        if !matches!(k.as_str(), KIND_PRESENTATION | KIND_DOCUMENT | KIND_WEBPAGE) {
            return Err(AppError::BadRequest(format!("invalid kind '{k}'")));
        }
    }
    // keep card_count meta in sync
    let mut patch = patch;
    if let Some(d) = &patch.data {
        let row = state.db.get_doc_any(&id)?;
        let mut meta: serde_json::Value = serde_json::from_str(&row.meta).unwrap_or(json!({}));
        meta["card_count"] = json!(d.cards.len());
        patch.meta = Some(meta);
    }
    let row = state.db.update_doc(&id, &patch)?;
    Ok(Json(json!({
        "id": row.id, "title": row.title, "updated_at": row.updated_at,
        "card_count": serde_json::from_str::<serde_json::Value>(&row.meta).ok().and_then(|m| m["card_count"].as_u64()).unwrap_or(0),
    })))
}

pub async fn delete_soft(State(state): St, Path(id): Path<String>) -> AppResult<impl IntoResponse> {
    state.db.trash_doc(&id)?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn restore(State(state): St, Path(id): Path<String>) -> AppResult<impl IntoResponse> {
    state.db.restore_doc(&id)?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn purge(State(state): St, Path(id): Path<String>) -> AppResult<impl IntoResponse> {
    state.db.delete_doc_forever(&id)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct ShareReq {
    pub enabled: bool,
}

pub async fn set_share(State(state): St, Path(id): Path<String>, Json(req): Json<ShareReq>) -> AppResult<impl IntoResponse> {
    let row = state.db.get_doc_any(&id)?;
    let slug = match (&row.share_slug, req.enabled) {
        (Some(s), true) => s.clone(),
        (Some(s), false) => s.clone(),
        (None, true) => {
            // 12-char unguessable slug
            let s: String = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
            s
        }
        (None, false) => return Ok(Json(json!({ "enabled": false, "slug": null }))),
    };
    let row = state.db.set_share(&id, req.enabled, &slug)?;
    Ok(Json(json!({ "enabled": row.share_enabled, "slug": row.share_slug })))
}

pub async fn analytics(State(state): St, Path(id): Path<String>) -> AppResult<impl IntoResponse> {
    Ok(Json(state.db.analytics(&id)?))
}

/// Starter templates — Gamma-style seeds users can instantiate with one click.
pub async fn templates() -> impl IntoResponse {
    let t = |id: &str, title: &str, kind: &str, theme: &str, desc: &str, cards: serde_json::Value| {
        json!({ "id": id, "title": title, "kind": kind, "theme": theme, "description": desc, "cards": cards })
    };
    Json(json!({ "templates": [
        t("pitch", "Startup Pitch Deck", "presentation", "midnight",
          "Problem → solution → traction → ask, in 6 punchy slides.",
          json!([
            { "layout": "cover", "blocks": [ {"type":"heading","text":"Your Startup","level":1}, {"type":"paragraph","md":"One line that makes investors lean in."} ] },
            { "layout": "bullets", "blocks": [ {"type":"heading","text":"The Problem","level":2}, {"type":"bullets","items":["Who hurts today, and how much","Why existing tools fail","The moment it became obvious"]} ] },
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"Our Solution","level":2}, {"type":"paragraph","md":"What you build and why it wins."} ] },
            { "layout": "stats", "blocks": [ {"type":"heading","text":"Traction","level":2}, {"type":"stats","items":[{"value":"10k","label":"weekly active users"},{"value":"32%","label":"month-over-month growth"}]} ] },
            { "layout": "two-col", "blocks": [ {"type":"heading","text":"Team & Roadmap","level":2}, {"type":"bullets","items":["Founders with unfair advantages","Next 2 quarters, concretely"]} ] },
            { "layout": "statement", "blocks": [ {"type":"heading","text":"The Ask","level":2}, {"type":"paragraph","md":"**$500k** to reach the next milestone in 12 months."} ] }
          ])),
        t("report", "Quarterly Report", "presentation", "graphite",
          "Numbers-first business review with KPI cards.",
          json!([
            { "layout": "cover", "blocks": [ {"type":"heading","text":"Q3 Business Review","level":1} ] },
            { "layout": "stats", "blocks": [ {"type":"heading","text":"Headline Numbers","level":2}, {"type":"stats","items":[{"value":"$4.2M","label":"revenue"},{"value":"18%","label":"margin"},{"value":"97%","label":"retention"}]} ] },
            { "layout": "bullets", "blocks": [ {"type":"heading","text":"Wins & Misses","level":2}, {"type":"bullets","items":["What went right","What slipped and why"]} ] },
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"Next Quarter","level":2}, {"type":"bullets","items":["Top 3 priorities"]} ] }
          ])),
        t("howto", "How-To Guide", "document", "botanical",
          "Step-by-step tutorial as a readable document.",
          json!([
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"Getting Started","level":2}, {"type":"paragraph","md":"What the reader will achieve."}, {"type":"numbered","items":["Prepare the prerequisites","Follow the steps","Verify the result"]} ] },
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"Step 1 — Prepare","level":2}, {"type":"paragraph","md":"Exact instructions with a callout for gotchas."}, {"type":"callout","variant":"tip","md":"Tip: save yourself an hour by doing X first."} ] },
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"Step 2 — Do the thing","level":2}, {"type":"paragraph","md":"The core instructions."} ] },
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"Troubleshooting","level":2}, {"type":"bullets","items":["Symptom → cause → fix"]} ] }
          ])),
        t("landing", "Product Landing Page", "webpage", "sunset",
          "Hero, features, social proof and CTA — as a shareable page.",
          json!([
            { "layout": "cover", "blocks": [ {"type":"heading","text":"Meet the Product","level":1}, {"type":"paragraph","md":"A one-sentence promise your customer instantly gets."} ] },
            { "layout": "bullets", "blocks": [ {"type":"heading","text":"Why teams switch","level":2}, {"type":"bullets","items":["Benefit one","Benefit two","Benefit three"]} ] },
            { "layout": "quote", "blocks": [ {"type":"quote","text":"It paid for itself in the first week.","attribution":"A happy customer"} ] },
            { "layout": "statement", "blocks": [ {"type":"paragraph","md":"**Ready to try it?** Sign up in 30 seconds."} ] }
          ])),
        t("lecture", "Lecture Notes", "document", "notebook",
          "Structured study notes with definitions and takeaways.",
          json!([
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"Key Concepts","level":2}, {"type":"bullets","items":["Definition 1","Definition 2"]} ] },
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"Worked Example","level":2}, {"type":"paragraph","md":"Walk through the example slowly."} ] },
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"Takeaways","level":2}, {"type":"numbered","items":["Takeaway one","Takeaway two"]} ] }
          ])),
        t("listicle", "Top-10 List", "webpage", "aurora",
          "Ranked listicle layout for shareable web content.",
          json!([
            { "layout": "cover", "blocks": [ {"type":"heading","text":"Top 10 Reasons…","level":1} ] },
            { "layout": "bullets", "blocks": [ {"type":"heading","text":"10. The honorable mention","level":2}, {"type":"paragraph","md":"Why it almost made the top."} ] },
            { "layout": "title-body", "blocks": [ {"type":"heading","text":"1. The winner","level":2}, {"type":"paragraph","md":"The reason everything above exists."} ] }
          ])),
    ] }))
}
