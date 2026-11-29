//! Document I/O engine — 100% pure Rust, no external processes.
//!
//! Export: PPTX/DOCX (native OOXML writers) · PDF (genpdf renderer) · MD/HTML/JSON (native)
//! Import: .md/.txt/.html native · .docx/.pptx via zip+XML readers · .pdf via pdf-extract

pub mod docx_native;
pub mod pdf;
pub mod pptx_native;
pub mod read;

use crate::errors::{AppError, AppResult};
use crate::models::Document;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ExportFormat {
    Pptx,
    Docx,
    Pdf,
    Md,
    Html,
    Json,
}

impl ExportFormat {
    pub fn parse(s: &str) -> AppResult<Self> {
        match s.to_lowercase().as_str() {
            "pptx" => Ok(ExportFormat::Pptx),
            "docx" => Ok(ExportFormat::Docx),
            "pdf" => Ok(ExportFormat::Pdf),
            "md" | "markdown" => Ok(ExportFormat::Md),
            "html" => Ok(ExportFormat::Html),
            "json" => Ok(ExportFormat::Json),
            other => Err(AppError::BadRequest(format!("unknown export format '{other}'"))),
        }
    }
    pub fn ext(&self) -> &'static str {
        match self {
            ExportFormat::Pptx => "pptx",
            ExportFormat::Docx => "docx",
            ExportFormat::Pdf => "pdf",
            ExportFormat::Md => "md",
            ExportFormat::Html => "html",
            ExportFormat::Json => "json",
        }
    }
    pub fn mime(&self) -> &'static str {
        match self {
            ExportFormat::Pptx => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            ExportFormat::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            ExportFormat::Pdf => "application/pdf",
            ExportFormat::Md => "text/markdown; charset=utf-8",
            ExportFormat::Html => "text/html; charset=utf-8",
            ExportFormat::Json => "application/json",
        }
    }
}

/// The result of an export: a file on disk ready to stream to the browser.
pub struct ExportedFile {
    pub path: std::path::PathBuf,
    pub backend: String,
}

pub fn export(
    cfg: &crate::config::Config,
    doc_title: &str,
    kind: &str,
    theme_id: &str,
    doc: &Document,
    format: ExportFormat,
) -> AppResult<ExportedFile> {
    let safe_title: String = doc_title
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");

    let fname = format!(
        "{}-{}.{}",
        if safe_title.is_empty() { "untitled" } else { &safe_title[..safe_title.len().min(60)] },
        chrono::Utc::now().format("%Y%m%d-%H%M%S"),
        format.ext()
    );
    std::fs::create_dir_all(&cfg.export_dir).map_err(AppError::Io)?;
    let out_path = cfg.export_dir.join(fname);

    match format {
        ExportFormat::Md => write_md(doc_title, doc, &out_path)?,
        ExportFormat::Json => write_json(doc_title, kind, doc, &out_path)?,
        ExportFormat::Html => write_html(doc_title, kind, theme_id, doc, &out_path)?,
        ExportFormat::Pptx => pptx_native::write_pptx(doc_title, theme_id, doc, &out_path)?,
        ExportFormat::Docx => docx_native::write_docx(doc_title, theme_id, doc, &out_path)?,
        ExportFormat::Pdf => pdf::export_pdf(doc_title, kind, theme_id, doc, &out_path)?,
    }

    Ok(ExportedFile {
        path: out_path,
        backend: match format {
            ExportFormat::Pptx => "native Rust OOXML writer".into(),
            ExportFormat::Docx => "native Rust OOXML writer".into(),
            ExportFormat::Pdf => "genpdf (pure Rust)".into(),
            _ => "native".into(),
        },
    })
}

fn write_md(title: &str, doc: &Document, out: &std::path::Path) -> AppResult<()> {
    let mut md = format!("# {title}\n\n");
    if !doc.subtitle.is_empty() {
        md.push_str(&format!("*{}*\n\n", doc.subtitle));
    }
    for (i, card) in doc.cards.iter().enumerate() {
        if i > 0 {
            md.push_str("\n---\n\n");
        }
        md.push_str(&card_to_md(card));
        md.push('\n');
    }
    std::fs::write(out, md).map_err(AppError::Io)
}

pub fn card_to_md(card: &crate::models::Card) -> String {
    let mut md = String::new();
    if let Some(t) = card.title() {
        md.push_str(&format!("## {t}\n\n"));
    }
    for b in &card.blocks {
        match b {
            crate::models::Block::Heading { text, level } => {
                md.push_str(&format!("{} {text}\n\n", "#".repeat(*level as usize)));
            }
            crate::models::Block::Paragraph { md: p } => md.push_str(&format!("{p}\n\n")),
            crate::models::Block::Bullets { items } => {
                for i in items {
                    md.push_str(&format!("- {i}\n"));
                }
                md.push('\n');
            }
            crate::models::Block::Numbered { items } => {
                for (n, i) in items.iter().enumerate() {
                    md.push_str(&format!("{}. {i}\n", n + 1));
                }
                md.push('\n');
            }
            crate::models::Block::Quote { text, attribution } => {
                md.push_str(&format!("> {text}\n"));
                if !attribution.is_empty() {
                    md.push_str(&format!("> — {attribution}\n"));
                }
                md.push('\n');
            }
            crate::models::Block::Code { lang, code } => md.push_str(&format!("```{lang}\n{code}\n```\n\n")),
            crate::models::Block::Callout { variant, md: c } => {
                md.push_str(&format!("> [{}] {c}\n\n", variant.to_uppercase()));
            }
            crate::models::Block::Stats { items } => {
                for s in items {
                    md.push_str(&format!("**{}** {}\n", s.value, s.label));
                }
                md.push('\n');
            }
            crate::models::Block::Image { alt, .. } => md.push_str(&format!("*({alt})*\n\n")),
            crate::models::Block::Divider => md.push_str("\n---\n\n"),
        }
    }
    md.trim_end().to_string()
}

fn write_json(title: &str, kind: &str, doc: &Document, out: &std::path::Path) -> AppResult<()> {
    let payload = serde_json::json!({
        "title": title,
        "kind": kind,
        "document": doc,
    });
    let s = serde_json::to_string_pretty(&payload).map_err(|e| AppError::Office(e.to_string()))?;
    std::fs::write(out, s).map_err(AppError::Io)
}

fn write_html(title: &str, kind: &str, theme_id: &str, doc: &Document, out: &std::path::Path) -> AppResult<()> {
    let theme = crate::themes::theme_or_default(theme_id);
    let body = crate::routes::share::render_document_html(title, kind, doc, theme, true);
    std::fs::write(out, body).map_err(AppError::Io)
}

/// ---- Import ----

pub struct ImportedDoc {
    pub title: String,
    pub kind: String,
    pub document: Document,
}

pub fn import_file(cfg: &crate::config::Config, filename: &str, bytes: &[u8]) -> AppResult<ImportedDoc> {
    let _ = cfg; // reserved for future per-format options
    let lower = filename.to_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");

    match ext {
        "md" | "markdown" | "txt" => {
            let text = String::from_utf8_lossy(bytes);
            Ok(import_from_text(&text, guess_kind(&text)))
        }
        "html" | "htm" => {
            let text = crate::ssrf::html_to_text(&String::from_utf8_lossy(bytes));
            Ok(import_from_text(&text, "webpage"))
        }
        "docx" => {
            let text = read::docx_to_text(bytes)?;
            Ok(import_from_text(&text, "document"))
        }
        "pptx" => {
            let text = read::pptx_to_text(bytes)?;
            Ok(import_from_text(&text, "presentation"))
        }
        "pdf" => pdf::import_pdf(bytes),
        _ => Err(AppError::Import(format!(
            "unsupported file type '.{ext}' — supported: md, txt, docx, pptx, pdf, html"
        ))),
    }
}

fn guess_kind(text: &str) -> &'static str {
    let words: Vec<&str> = text.split_whitespace().collect();
    let n = words.len();
    let bullet_lines = text.lines().filter(|l| {
        let t = l.trim();
        t.starts_with("- ") || t.starts_with("* ") || t.starts_with("• ")
    }).count();
    let total_lines = text.lines().filter(|l| !l.trim().is_empty()).count().max(1);
    if bullet_lines * 100 / total_lines > 25 {
        "presentation"
    } else if n > 1200 {
        "document"
    } else {
        "presentation"
    }
}

/// Turn extracted text into a Gamma document (cards at ## headings).
pub fn import_from_text(text: &str, kind: &str) -> ImportedDoc {
    let (title, card_blocks) = crate::markdown::md_to_cards(text);
    let mut cards = Vec::new();
    for blocks in card_blocks {
        let mut card = Document::new_card(&uuid::Uuid::new_v4().to_string());
        card.layout = "title-body".into();
        card.blocks = blocks;
        if card.title().is_some() {
            card.layout = if cards.is_empty() { "cover" } else { "title-body" }.into();
        }
        cards.push(card);
    }
    ImportedDoc {
        title: title.unwrap_or_else(|| "Imported document".into()),
        kind: kind.to_string(),
        document: Document {
            subtitle: String::new(),
            cards,
            visual_style: "illustration".into(),
        },
    }
}
