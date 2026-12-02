//! Public share pages: published documents as standalone themed web pages,
//! plus privacy-preserving analytics beacons.

use crate::errors::AppResult;
use crate::models::Document;
use crate::routes::St;
use crate::themes::Theme;
use axum::extract::{Path, State};
use axum::response::{Html, IntoResponse};
use axum::Json;
use serde_json::json;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// GET /s/:slug — the shareable, read-only themed page.
pub async fn shared_page(State(state): St, Path(slug): Path<String>) -> AppResult<Html<String>> {
    let row = state.db.find_shared(&slug)?;
    let doc: Document = serde_json::from_str(&row.data).unwrap_or(Document {
        subtitle: String::new(),
        cards: vec![],
        visual_style: "illustration".into(),
    });
    let theme = crate::themes::theme_or_default(&row.theme);
    Ok(Html(render_document_html(&row.title, &row.kind, &doc, theme, false)))
}

/// GET /s/:slug/api — JSON for the share page's progressive enhancements.
pub async fn shared_api(State(state): St, Path(slug): Path<String>) -> AppResult<impl IntoResponse> {
    let row = state.db.find_shared(&slug)?;
    let doc: Document = serde_json::from_str(&row.data).unwrap_or(Document {
        subtitle: String::new(),
        cards: vec![],
        visual_style: "illustration".into(),
    });
    Ok(Json(json!({
        "title": row.title,
        "kind": row.kind,
        "theme": row.theme,
        "document": doc,
    })))
}

/// POST /s/:slug/view — beacon on page open (visitor is a salted hash, never an IP).
pub async fn track_view(State(state): St, Path(slug): Path<String>, headers: axum::http::HeaderMap) -> AppResult<impl IntoResponse> {
    let row = state.db.find_shared(&slug)?;
    let visitor = visitor_hash(&headers);
    state.db.track_event(&row.id, "view", &visitor)?;
    Ok(Json(json!({ "ok": true })))
}

/// POST /s/:slug/card-view — beacon when a reader scrolls a card into view.
#[derive(serde::Deserialize)]
pub struct CardViewReq {
    pub card_index: usize,
}

pub async fn track_card_view(
    State(state): St,
    Path(slug): Path<String>,
    headers: axum::http::HeaderMap,
    axum::Json(req): axum::Json<CardViewReq>,
) -> AppResult<impl IntoResponse> {
    let row = state.db.find_shared(&slug)?;
    let visitor = visitor_hash(&headers);
    let _ = state.db.track_event(&row.id, "card_view", &visitor);
    let _ = state.db.track_event(&row.id, &format!("card_{}", req.card_index.min(50)), &visitor);
    Ok(Json(json!({ "ok": true })))
}

/// Privacy-preserving visitor id: hash(client ip + user-agent + daily salt).
/// We never store raw IPs.
fn visitor_hash(headers: &axum::http::HeaderMap) -> String {
    let ip = headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("local");
    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let day = chrono::Utc::now().format("%Y%m%d").to_string();
    let mut hasher = DefaultHasher::new();
    ip.hash(&mut hasher);
    ua.hash(&mut hasher);
    day.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Server-rendered themed HTML for a document — thin delegate to the shared
/// renderer in `gammalocal_lib::htmlpage` (used by share pages and exports).
pub fn render_document_html(title: &str, kind: &str, doc: &Document, theme: &Theme, standalone_export: bool) -> String {
    gammalocal_lib::htmlpage::render_document_html(title, kind, doc, theme, standalone_export)
}

#[allow(dead_code)]
fn _unused_legacy_renderer(title: &str, kind: &str, doc: &Document, theme: &Theme, standalone_export: bool) -> String {
    let mut body = String::new();

    // Cover card: title + subtitle
    body.push_str(&format!(
        r#"<header class="card cover"><h1>{t}</h1>{sub}</header>"#,
        t = crate::models::xml_escape(title),
        sub = if doc.subtitle.is_empty() {
            String::new()
        } else {
            format!("<p class=\"subtitle\">{}</p>", crate::markdown::inline_md_html(&doc.subtitle))
        }
    ));

    for (i, card) in doc.cards.iter().enumerate() {
        let card_title = card.title().unwrap_or("");
        let is_first = i == 0;
        let mut inner = String::new();

        if !card_title.is_empty() && !(is_first && card_title == title) {
            inner.push_str(&format!("<h2>{}</h2>", crate::models::xml_escape(card_title)));
        }

        for b in &card.blocks {
            match b {
                crate::models::Block::Heading { text, level } => {
                    let tag = match level {
                        1 => "h1",
                        2 => "h2",
                        _ => "h3",
                    };
                    inner.push_str(&format!("<{tag}>{}</{tag}>", crate::markdown::inline_md_html(text)));
                }
                crate::models::Block::Paragraph { md } => {
                    inner.push_str(&format!("<p>{}</p>", crate::markdown::inline_md_html(md)));
                }
                crate::models::Block::Bullets { items } => {
                    let lis = items
                        .iter()
                        .map(|it| format!("<li>{}</li>", crate::markdown::inline_md_html(it)))
                        .collect::<String>();
                    inner.push_str(&format!("<ul>{lis}</ul>"));
                }
                crate::models::Block::Numbered { items } => {
                    let lis = items
                        .iter()
                        .map(|it| format!("<li>{}</li>", crate::markdown::inline_md_html(it)))
                        .collect::<String>();
                    inner.push_str(&format!("<ol>{lis}</ol>"));
                }
                crate::models::Block::Quote { text, attribution } => {
                    let attr = if attribution.is_empty() {
                        String::new()
                    } else {
                        format!("<footer>— {}</footer>", crate::models::xml_escape(attribution))
                    };
                    inner.push_str(&format!(
                        "<blockquote><p>{}</p>{attr}</blockquote>",
                        crate::markdown::inline_md_html(text)
                    ));
                }
                crate::models::Block::Code { lang, code } => {
                    inner.push_str(&format!(
                        "<pre data-lang=\"{}\"><code>{}</code></pre>",
                        crate::models::xml_escape(lang),
                        crate::models::xml_escape(code)
                    ));
                }
                crate::models::Block::Callout { variant, md } => {
                    inner.push_str(&format!(
                        "<aside class=\"callout {variant}\">{}</aside>",
                        crate::markdown::inline_md_html(md)
                    ));
                }
                crate::models::Block::Stats { items } => {
                    let stats = items
                        .iter()
                        .map(|s| {
                            format!(
                                "<div class=\"stat\"><div class=\"stat-value\">{}</div><div class=\"stat-label\">{}</div></div>",
                                crate::models::xml_escape(&s.value),
                                crate::models::xml_escape(&s.label)
                            )
                        })
                        .collect::<String>();
                    inner.push_str(&format!("<div class=\"stats\">{stats}</div>"));
                }
                crate::models::Block::Image { src, alt, caption } => {
                    // src is either a data: URL (uploaded image) or nothing (skip);
                    // remote src is not allowed in published pages (privacy + security).
                    if src.starts_with("data:image/") {
                        let cap = if caption.is_empty() {
                            String::new()
                        } else {
                            format!("<figcaption>{}</figcaption>", crate::models::xml_escape(caption))
                        };
                        inner.push_str(&format!(
                            "<figure><img src=\"{}\" alt=\"{}\" loading=\"lazy\"/>{cap}</figure>",
                            crate::models::xml_escape(src),
                            crate::models::xml_escape(alt)
                        ));
                    } else if !alt.is_empty() {
                        inner.push_str(&format!("<p class=\"img-note\">[{}</p>]", crate::models::xml_escape(alt)));
                    }
                }
                crate::models::Block::Divider => inner.push_str("<hr/>"),
            }
        }

        // AI visual (sanitized at generation time; re-checked defensively)
        if let Some(svg) = &card.visual {
            if svg.starts_with("<svg") && !svg.to_lowercase().contains("<script") {
                let visual = format!("<div class=\"visual\" aria-hidden=\"true\">{svg}</div>");
                if matches!(card.layout.as_str(), "image-left" | "image-right" | "two-col") || card.blocks.len() <= 2 {
                    inner = format!("<div class=\"split\">{inner}{visual}</div>");
                } else {
                    inner.push_str(&visual);
                }
            }
        }

        let layout_cls = if is_first { "card first" } else { "card" };
        body.push_str(&format!(
            "<section class=\"{layout_cls}\" data-card=\"{i}\"><div class=\"card-inner\">{inner}</div></section>"
        ));
    }

    let bg_css = &theme.bg.css;
    let bg_style = match theme.bg.style {
        "grid" => format!("{bg_css}; background-size: 28px 28px"),
        "dots" => format!("{bg_css}; background-size: 22px 22px"),
        _ => bg_css.to_string(),
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>{title_esc} — GammaLocal</title>
<style>
:root {{
  --bg: {bg}; --surface: {surface}; --text: {text}; --muted: {muted};
  --a1: {a1}; --a2: {a2}; --a3: {a3}; --radius: {radius};
  --display: {display}; --body: {bodyfont};
}}
* {{ box-sizing: border-box; }}
body {{
  margin: 0; background-color: var(--bg); background-image: {bg_style};
  color: var(--text); font-family: var(--body); line-height: 1.65;
  -webkit-font-smoothing: antialiased;
}}
.wrap {{ max-width: 860px; margin: 0 auto; padding: 48px 20px 96px; }}
.card {{
  background: var(--surface); border-radius: var(--radius);
  padding: 44px 48px; margin: 22px 0;
  box-shadow: 0 1px 2px rgba(0,0,0,.06), 0 12px 32px rgba(0,0,0,.07);
  border: 1px solid color-mix(in srgb, var(--text) 7%, transparent);
}}
.card.cover {{ background: linear-gradient(135deg, color-mix(in srgb, var(--a1) 14%, var(--surface)), var(--surface)); }}
h1 {{ font-family: var(--display); font-size: 2.6rem; line-height: 1.15; margin: 0 0 10px; }}
h2 {{ font-family: var(--display); font-size: 1.7rem; margin: 0 0 14px; }}
h3 {{ font-family: var(--display); font-size: 1.25rem; margin: 20px 0 8px; }}
p {{ margin: 10px 0; font-size: 1.05rem; }}
.subtitle {{ color: var(--muted); font-size: 1.2rem; }}
ul, ol {{ padding-left: 1.4em; }}
li {{ margin: 7px 0; }}
blockquote {{
  margin: 16px 0; padding: 14px 20px; border-left: 4px solid var(--a1);
  background: color-mix(in srgb, var(--a1) 7%, transparent); border-radius: 8px;
}}
blockquote footer {{ color: var(--muted); margin-top: 6px; font-size: .95rem; }}
pre {{
  background: color-mix(in srgb, var(--text) 6%, transparent); padding: 16px;
  border-radius: 10px; overflow-x: auto; font-size: .9rem;
}}
code {{ font-family: ui-monospace, 'JetBrains Mono', monospace; font-size: .92em; }}
.callout {{ padding: 14px 18px; border-radius: 10px; margin: 14px 0; background: color-mix(in srgb, var(--a2) 10%, transparent); }}
.callout.warn {{ background: color-mix(in srgb, var(--a3) 14%, transparent); }}
.stats {{ display: flex; flex-wrap: wrap; gap: 18px; margin: 18px 0; }}
.stat {{ flex: 1 1 160px; background: color-mix(in srgb, var(--a1) 8%, transparent); border-radius: 12px; padding: 18px; text-align: center; }}
.stat-value {{ font-family: var(--display); font-size: 2rem; font-weight: 700; color: var(--a1); }}
.stat-label {{ color: var(--muted); font-size: .95rem; }}
.split {{ display: grid; grid-template-columns: 1.2fr .8fr; gap: 26px; align-items: center; }}
@media (max-width: 700px) {{ .split {{ grid-template-columns: 1fr; }} .card {{ padding: 28px 24px; }} }}
.visual svg {{ width: 100%; height: auto; border-radius: 12px; }}
figure {{ margin: 16px 0; }} img {{ max-width: 100%; border-radius: 10px; }}
hr {{ border: none; border-top: 2px solid color-mix(in srgb, var(--text) 10%, transparent); margin: 20px 0; }}
footer.brand {{ text-align: center; color: var(--muted); font-size: .85rem; margin-top: 40px; }}
.img-note {{ color: var(--muted); font-style: italic; }}
.badge {{ display: inline-block; font-size: .78rem; letter-spacing: .08em; text-transform: uppercase; color: var(--a1); font-weight: 700; margin-bottom: 8px; }}
</style>
</head>
<body><div class="wrap">
{badge}{body}
<footer class="brand">Made with GammaLocal — AI presentations, documents &amp; webpages, 100% local</footer>
</div>
{script}
</body></html>"#,
        title_esc = crate::models::xml_escape(title),
        bg = theme.colors.bg,
        surface = theme.colors.surface,
        text = theme.colors.text,
        muted = theme.colors.muted,
        a1 = theme.colors.accent1,
        a2 = theme.colors.accent2,
        a3 = theme.colors.accent3,
        radius = theme.radius,
        display = theme.fonts.display,
        bodyfont = theme.fonts.body,
        bg_style = bg_style,
        badge = if !standalone_export {
            format!("<div class=\"badge\">{}</div>", crate::models::xml_escape(kind))
        } else {
            String::new()
        },
        body = body,
        script = if standalone_export {
            String::new()
        } else {
            // progressive enhancement: analytics beacons (no third parties)
            r#"<script>
fetch(location.pathname + '/view', {method:'POST'}).catch(()=>{});
try {
  const io = new IntersectionObserver((es) => {
    es.forEach((e) => {
      if (e.isIntersecting) {
        const i = e.target.getAttribute('data-card') || '0';
        fetch(location.pathname + '/card-view', {
          method: 'POST',
          headers: {'Content-Type': 'application/json'},
          body: JSON.stringify({card_index: Number(i)})
        }).catch(()=>{});
        io.unobserve(e.target);
      }
    });
  }, {threshold: 0.4});
  document.querySelectorAll('[data-card]').forEach((el) => io.observe(el));
} catch (e) {}
</script>"#.to_string()
        },
    )
}
