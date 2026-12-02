//! Server-rendered themed HTML for a document.
//!
//! Shared by the web server's public share pages and the native desktop app's
//! HTML export. One renderer keeps both outputs identical.

use crate::markdown::inline_md_html;
use crate::models::{xml_escape, Document};
use crate::themes::Theme;

pub fn render_document_html(title: &str, kind: &str, doc: &Document, theme: &Theme, standalone_export: bool) -> String {
    let mut body = String::new();

    // Cover card: title + subtitle
    body.push_str(&format!(
        r#"<header class="card cover"><h1>{t}</h1>{sub}</header>"#,
        t = xml_escape(title),
        sub = if doc.subtitle.is_empty() {
            String::new()
        } else {
            format!("<p class=\"subtitle\">{}</p>", inline_md_html(&doc.subtitle))
        }
    ));

    for (i, card) in doc.cards.iter().enumerate() {
        let card_title = card.title().unwrap_or("");
        let is_first = i == 0;
        let mut inner = String::new();

        if !card_title.is_empty() && !(is_first && card_title == title) {
            inner.push_str(&format!("<h2>{}</h2>", xml_escape(card_title)));
        }

        for b in &card.blocks {
            match b {
                crate::models::Block::Heading { text, level } => {
                    let tag = match level {
                        1 => "h1",
                        2 => "h2",
                        _ => "h3",
                    };
                    inner.push_str(&format!("<{tag}>{}</{tag}>", inline_md_html(text)));
                }
                crate::models::Block::Paragraph { md } => {
                    inner.push_str(&format!("<p>{}</p>", inline_md_html(md)));
                }
                crate::models::Block::Bullets { items } => {
                    let lis = items
                        .iter()
                        .map(|it| format!("<li>{}</li>", inline_md_html(it)))
                        .collect::<String>();
                    inner.push_str(&format!("<ul>{lis}</ul>"));
                }
                crate::models::Block::Numbered { items } => {
                    let lis = items
                        .iter()
                        .map(|it| format!("<li>{}</li>", inline_md_html(it)))
                        .collect::<String>();
                    inner.push_str(&format!("<ol>{lis}</ol>"));
                }
                crate::models::Block::Quote { text, attribution } => {
                    let attr = if attribution.is_empty() {
                        String::new()
                    } else {
                        format!("<footer>— {}</footer>", xml_escape(attribution))
                    };
                    inner.push_str(&format!(
                        "<blockquote><p>{}</p>{attr}</blockquote>",
                        inline_md_html(text)
                    ));
                }
                crate::models::Block::Code { lang, code } => {
                    inner.push_str(&format!(
                        "<pre data-lang=\"{}\"><code>{}</code></pre>",
                        xml_escape(lang),
                        xml_escape(code)
                    ));
                }
                crate::models::Block::Callout { variant, md } => {
                    inner.push_str(&format!(
                        "<aside class=\"callout {variant}\">{}</aside>",
                        inline_md_html(md)
                    ));
                }
                crate::models::Block::Stats { items } => {
                    let stats = items
                        .iter()
                        .map(|s| {
                            format!(
                                "<div class=\"stat\"><div class=\"stat-value\">{}</div><div class=\"stat-label\">{}</div></div>",
                                xml_escape(&s.value),
                                xml_escape(&s.label)
                            )
                        })
                        .collect::<String>();
                    inner.push_str(&format!("<div class=\"stats\">{stats}</div>"));
                }
                crate::models::Block::Image { src, alt, caption } => {
                    if src.starts_with("data:image/") {
                        let cap = if caption.is_empty() {
                            String::new()
                        } else {
                            format!("<figcaption>{}</figcaption>", xml_escape(caption))
                        };
                        inner.push_str(&format!(
                            "<figure><img src=\"{}\" alt=\"{}\" loading=\"lazy\"/>{cap}</figure>",
                            xml_escape(src),
                            xml_escape(alt)
                        ));
                    } else if !alt.is_empty() {
                        inner.push_str(&format!("<p class=\"img-note\">[{}</p>]", xml_escape(alt)));
                    }
                }
                crate::models::Block::Divider => inner.push_str("<hr/>"),
            }
        }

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
        title_esc = xml_escape(title),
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
            format!("<div class=\"badge\">{}</div>", xml_escape(kind))
        } else {
            String::new()
        },
        body = body,
        script = if standalone_export {
            String::new()
        } else {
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
</script>"#
            .to_string()
        },
    )
}
