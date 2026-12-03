//! AI generation endpoints (SSE streaming): outline → cards pipeline, rewrite,
//! continue, chat and AI visuals. All powered by the local llama.cpp server.

use crate::db::DocPatch;
use crate::errors::{AppError, AppResult};
use crate::llm::{stream_chat, ChatMsg};
use crate::models::{Block, Card, Document};
use crate::prompts;
use crate::routes::{AppState, St};
use crate::themes::{theme_or_default, THEMES};
use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use futures::StreamExt;
use serde::Deserialize;
use serde_json::json;
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::OwnedSemaphorePermit;

// ---------- status ----------

pub async fn status(State(state): St) -> Json<serde_json::Value> {
    let healthy = state.llama.health_ok_pub().await;
    Json(json!({
        "llm_ready": healthy,
        "llm_url": state.cfg.llama_base_url(),
        "model": state.cfg.model_path.file_name().map(|s| s.to_string_lossy()).unwrap_or_default(),
        "ctx": state.cfg.ctx_size,
        "themes": THEMES.iter().map(|t| json!({
            "id": t.id,
            "name": t.name,
            "dark": t.dark,
            "colors": {
                "bg": t.colors.bg,
                "surface": t.colors.surface,
                "text": t.colors.text,
                "muted": t.colors.muted,
                "accent1": t.colors.accent1,
                "accent2": t.colors.accent2,
                "accent3": t.colors.accent3,
            },
            "fonts": { "display": t.fonts.display, "body": t.fonts.body },
            "radius": t.radius,
        })).collect::<Vec<_>>(),
    }))
}

// ---------- outline ----------

#[derive(Deserialize)]
pub struct OutlineReq {
    pub prompt: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default = "default_count")]
    pub card_count: usize,
    #[serde(default = "default_tone")]
    pub tone: String,
    #[serde(default)]
    pub audience: String,
    #[serde(default = "default_theme")]
    pub theme: String,
}

fn default_kind() -> String {
    "presentation".into()
}
fn default_count() -> usize {
    8
}
fn default_tone() -> String {
    "professional".into()
}
fn default_theme() -> String {
    "aurora".into()
}

#[derive(serde::Deserialize)]
pub(crate) struct OutlineCard {
    title: String,
    #[serde(default)]
    points: Vec<String>,
    #[serde(default)]
    layout: Option<String>,
    #[serde(default)]
    visual: Option<String>,
}

#[derive(serde::Deserialize)]
struct OutlineOut {
    title: String,
    #[serde(default)]
    subtitle: String,
    cards: Vec<OutlineCard>,
}

pub async fn outline(State(state): St, Json(req): Json<OutlineReq>) -> AppResult<Json<serde_json::Value>> {
    validate_prompt(&req.prompt)?;
    let card_count = req.card_count.clamp(2, 20);
    let _permit = acquire(&state).await?;

    let theme = theme_or_default(&req.theme);
    let (msgs, opts) = prompts::outline(&req.prompt, &req.kind, card_count, &req.tone, &req.audience, theme.name);

    let out: OutlineOut = crate::llm::chat_json(state.llama.clone(), msgs, opts).await?;

    // Create the document immediately so the outline is editable & persisted.
    let id = uuid::Uuid::new_v4().to_string();
    let doc = Document {
        subtitle: out.subtitle.chars().take(300).collect(),
        cards: vec![],
        visual_style: "illustration".into(),
    };
    let meta = json!({
        "gen_prompt": req.prompt,
        "gen_tone": req.tone,
        "gen_audience": req.audience,
        "outline": out.cards.iter().map(|c| json!({
            "title": c.title, "points": c.points, "layout": c.layout, "visual": c.visual
        })).collect::<Vec<_>>(),
        "card_count": out.cards.len(),
    });
    let title: String = out.title.chars().take(200).collect();
    state.db.insert_doc(&id, &title, &req.kind, &req.theme, &doc, &meta)?;

    Ok(Json(json!({
        "doc_id": id,
        "title": title,
        "subtitle": doc.subtitle,
        "cards": out.cards.iter().map(|c| json!({
            "title": c.title,
            "points": c.points,
            "layout": c.layout.clone().unwrap_or_default(),
            "visual": c.visual.clone().unwrap_or_default(),
        })).collect::<Vec<_>>(),
    })))
}

fn validate_prompt(p: &str) -> AppResult<()> {
    if p.trim().len() < 3 {
        return Err(AppError::BadRequest("prompt too short".into()));
    }
    if p.len() > 8000 {
        return Err(AppError::BadRequest("prompt too long (max 8000 chars)".into()));
    }
    Ok(())
}

async fn acquire(state: &AppState) -> AppResult<OwnedSemaphorePermit> {
    state
        .ai_sem
        .clone()
        .try_acquire_owned()
        .map_err(|_| AppError::LlmUnavailable("another AI operation is running — try again in a moment".into()))
}

// ---------- card content (SSE) ----------

#[derive(Deserialize)]
pub struct CardsReq {
    pub doc_id: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub generate_visuals: bool,
    pub cards: Vec<OutlineCard>,
    #[serde(default = "default_tone")]
    pub tone: String,
    #[serde(default)]
    pub kind_override: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    /// When true, generated cards are appended to the existing document instead
    /// of replacing its cards (used by "continue half-baked document").
    #[serde(default)]
    pub append: bool,
}

pub async fn cards(State(state): St, Json(req): Json<CardsReq>) -> Result<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>, AppError> {
    if req.cards.is_empty() || req.cards.len() > 30 {
        return Err(AppError::BadRequest("cards must be between 1 and 30".into()));
    }
    let permit = acquire(&state).await?;
    let llama = state.llama.clone();
    let db = state.db.clone();
    let doc_id = req.doc_id.clone();
    let theme = theme_or_default(&req.theme);

    let row = db.get_doc(&doc_id)?;
    let kind = req.kind_override.clone().unwrap_or(row.kind);
    let doc_title = req.title.clone().unwrap_or(row.title);
    let doc_subtitle = req.subtitle.unwrap_or_default();
    let outline_titles: Vec<String> = req.cards.iter().map(|c| c.title.clone()).collect();
    let total = req.cards.len();

    // Append mode: keep existing cards and add new ones at the end.
    let existing: Document = serde_json::from_str(&row.data).unwrap_or(Document {
        subtitle: String::new(),
        cards: vec![],
        visual_style: "illustration".into(),
    });
    let mut cards: Vec<Card> = if req.append { existing.cards.clone() } else { Vec::new() };

    let stream = async_stream::stream! {
        let _permit = permit; // held for the whole generation


        for (idx, oc) in req.cards.iter().enumerate() {
            yield Ok(evt("card_start", json!({"index": idx, "title": oc.title})));

            let (msgs, opts) = prompts::card_content(
                &kind, &req.tone, &doc_title, &doc_subtitle, &outline_titles,
                idx, &oc.title, &oc.points, oc.visual.as_deref().unwrap_or(""),
                total,
            );

            let mut card_md = String::new();
            let mut stream_s = std::pin::pin!(stream_chat(llama.clone(), msgs, opts));
            while let Some(item) = stream_s.next().await {
                match item {
                    Ok(delta) => {
                        card_md.push_str(&delta);
                        yield Ok(evt("delta", json!({"index": idx, "text": delta})));
                    }
                    Err(e) => {
                        yield Ok(evt("card_error", json!({"index": idx, "message": e.to_string()})));
                        break;
                    }
                }
            }
            drop(stream_s);

            // strip any stray fences the model added
            let cleaned = clean_card_md(&card_md, &oc.title);
            let blocks = crate::markdown::parse_document(&cleaned);
            let mut card = Document::new_card(&uuid::Uuid::new_v4().to_string());
            card.layout = pick_layout(oc, idx, &blocks);
            card.blocks = if blocks.is_empty() {
                vec![Block::Paragraph { md: cleaned.trim().to_string() }]
            } else {
                blocks
            };
            yield Ok(evt("card_done", json!({"index": idx, "layout": card.layout})));

            // AI visual per card (optional)
            if req.generate_visuals {
                match generate_visual_inner(&llama, theme, oc.visual.as_deref().unwrap_or(&oc.title), &doc_title).await {
                    Ok(svg) => {
                        card.visual = Some(svg);
                        yield Ok(evt("visual_done", json!({"index": idx})));
                    }
                    Err(e) => {
                        yield Ok(evt("visual_error", json!({"index": idx, "message": e.to_string()})));
                    }
                }
            }

            cards.push(card);

            // Persist after every card so progress survives disconnects.
            let _ = db.update_doc(&doc_id, &DocPatch {
                title: None, kind: None, theme: None, data: None,
                meta: Some(json!({
                    "outline": req.cards.iter().map(|c| json!({
                        "title": c.title, "points": c.points, "layout": c.layout, "visual": c.visual
                    })).collect::<Vec<_>>(),
                    "card_count": cards.len() + 1,
                })),
            });
            let _ = db.update_doc(&doc_id, &DocPatch {
                title: Some(doc_title.clone()), kind: None, theme: None,
                data: Some(Document {
                    subtitle: doc_subtitle.clone(),
                    cards: cards.clone(),
                    visual_style: "illustration".into(),
                }),
                meta: None,
            });
        }

        yield Ok(evt("done", json!({"card_count": cards.len()})));
    };

    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// SSE event helper: single-line JSON payload (safe for fetch-stream parsing).
fn evt(name: &str, payload: serde_json::Value) -> Event {
    Event::default().event(name).data(serde_json::to_string(&payload).unwrap_or_default())
}

fn pick_layout(oc: &OutlineCard, idx: usize, blocks: &[Block]) -> String {
    match oc.layout.as_deref() {
        Some(l) if crate::models::LAYOUTS.contains(&l) => l.to_string(),
        _ => {
            if idx == 0 {
                "cover".into()
            } else if blocks.iter().any(|b| matches!(b, Block::Stats { .. })) {
                "stats".into()
            } else {
                "title-body".into()
            }
        }
    }
}

fn clean_card_md(md: &str, expected_title: &str) -> String {
    let s = md
        .trim()
        .trim_start_matches("```markdown")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim()
        .to_string();

    // Small models sometimes prefix the first line with a quote marker or omit
    // the title. Normalize so every generated card has a heading block.
    let first_line = s.lines().next().unwrap_or("").trim();
    let cleaned_first = first_line.trim_start_matches('>').trim();
    let title_norm = expected_title.to_lowercase();
    if first_line.starts_with("##") {
        s
    } else if cleaned_first.to_lowercase() == title_norm {
        let rest = s[first_line.len()..].trim_start();
        format!("## {expected_title}\n{rest}")
    } else {
        format!("## {expected_title}\n{s}")
    }
}

// ---------- rewrite (SSE) ----------

#[derive(Deserialize)]
pub struct RewriteReq {
    pub action: String,
    pub selection: String,
    #[serde(default)]
    pub context: String,
}

pub async fn rewrite(State(state): St, Json(req): Json<RewriteReq>) -> Result<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>, AppError> {
    if req.selection.trim().is_empty() || req.selection.len() > 4000 {
        return Err(AppError::BadRequest("selection must be 1-4000 chars".into()));
    }
    let permit = acquire(&state).await?;
    let (msgs, opts) = prompts::rewrite(&req.action, &req.selection, &req.context);

    let stream = async_stream::stream! {
        let _permit = permit;
        let mut s = std::pin::pin!(stream_chat(state.llama.clone(), msgs, opts));
        while let Some(item) = s.next().await {
            match item {
                Ok(delta) => {
                    yield Ok(Event::default().event("delta").data(
                        serde_json::to_string(&json!({"text": delta})).unwrap_or_default(),
                    ));
                }
                Err(e) => {
                    yield Ok(Event::default().event("error").data(
                        serde_json::to_string(&json!({"message": e.to_string()})).unwrap_or_default(),
                    ));
                    return;
                }
            }
        }
        yield Ok(Event::default().event("done").data("{}"));
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

// ---------- continue writing (SSE) ----------

#[derive(Deserialize)]
pub struct ContinueReq {
    pub context: String,
    #[serde(default = "default_kind")]
    pub kind: String,
}

pub async fn continue_writing(State(state): St, Json(req): Json<ContinueReq>) -> Result<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>, AppError> {
    if req.context.len() > 6000 {
        return Err(AppError::BadRequest("context too long".into()));
    }
    let permit = acquire(&state).await?;
    let (msgs, opts) = prompts::continue_writing(&req.context, &req.kind);

    let stream = async_stream::stream! {
        let _permit = permit;
        let mut s = std::pin::pin!(stream_chat(state.llama.clone(), msgs, opts));
        while let Some(item) = s.next().await {
            match item {
                Ok(delta) => {
                    yield Ok(Event::default().event("delta").data(
                        serde_json::to_string(&json!({"text": delta})).unwrap_or_default(),
                    ));
                }
                Err(e) => {
                    yield Ok(Event::default().event("error").data(
                        serde_json::to_string(&json!({"message": e.to_string()})).unwrap_or_default(),
                    ));
                    return;
                }
            }
        }
        yield Ok(Event::default().event("done").data("{}"));
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

// ---------- chat about the document (SSE) ----------

#[derive(Deserialize)]
pub struct ChatReq {
    #[serde(default)]
    pub doc_title: String,
    #[serde(default)]
    pub doc_text: String,
    #[serde(default)]
    pub history: Vec<ChatMsg>,
    pub question: String,
}

pub async fn chat(State(state): St, Json(req): Json<ChatReq>) -> Result<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>, AppError> {
    if req.question.trim().is_empty() || req.question.len() > 4000 {
        return Err(AppError::BadRequest("question must be 1-4000 chars".into()));
    }
    let permit = acquire(&state).await?;
    let doc_text = if req.doc_text.len() > 6000 {
        // keep head + tail of long docs inside the small context
        let head: String = req.doc_text.chars().take(3000).collect();
        let tail: String = req.doc_text.chars().skip(req.doc_text.chars().count() - 3000).collect();
        format!("{head}\n[...]\n{tail}")
    } else {
        req.doc_text.clone()
    };
    let msgs = prompts::chat_about(&req.doc_title, &doc_text, &req.history, &req.question);

    let stream = async_stream::stream! {
        let _permit = permit;
        let mut s = std::pin::pin!(stream_chat(state.llama.clone(), msgs, crate::llm::ChatOptions { temperature: 0.6, max_tokens: 500, ..Default::default() }));
        while let Some(item) = s.next().await {
            match item {
                Ok(delta) => {
                    yield Ok(Event::default().event("delta").data(
                        serde_json::to_string(&json!({"text": delta})).unwrap_or_default(),
                    ));
                }
                Err(e) => {
                    yield Ok(Event::default().event("error").data(
                        serde_json::to_string(&json!({"message": e.to_string()})).unwrap_or_default(),
                    ));
                    return;
                }
            }
        }
        yield Ok(Event::default().event("done").data("{}"));
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

// ---------- AI visual ----------

#[derive(Deserialize)]
pub struct VisualReq {
    pub query: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_visual_style")]
    pub style: String,
    #[serde(default)]
    pub doc_title: String,
}

fn default_visual_style() -> String {
    "illustration".into()
}

pub async fn visual(State(state): St, Json(req): Json<VisualReq>) -> AppResult<Json<serde_json::Value>> {
    if req.query.trim().is_empty() {
        return Err(AppError::BadRequest("visual query required".into()));
    }
    let _permit = acquire(&state).await?;
    let theme = theme_or_default(&req.theme);
    let svg = generate_visual_inner(&state.llama, theme, &req.query, &req.doc_title).await?;
    Ok(Json(json!({ "svg": svg })))
}

async fn generate_visual_inner(
    llama: &Arc<crate::llm::LlamaServer>,
    theme: &crate::themes::Theme,
    query: &str,
    _doc_title: &str,
) -> AppResult<String> {
    let palette = format!(
        "#{}, #{}, #{} and white/black at low opacity",
        theme.colors.accent1, theme.colors.accent2, theme.colors.accent3
    );
    let (msgs, opts) = prompts::visual_svg(theme.name, &palette, query, "illustration");

    let raw = crate::llm::chat(llama.clone(), msgs, opts).await?;
    match crate::svg_san::sanitize(&raw) {
        Ok(svg) => Ok(svg),
        Err(_) => {
            // deterministic decorative fallback — never leave a card empty-handed
            let seed = query.bytes().map(|b| b as u64).fold(7u64, |a, b| a.wrapping_mul(31).wrapping_add(b));
            Ok(crate::svg_san::fallback_svg(theme.colors.accent1, theme.colors.accent2, theme.colors.accent3, seed))
        }
    }
}
