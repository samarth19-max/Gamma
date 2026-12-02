//! PDF export (pure-Rust genpdf renderer) and PDF import (pdf-extract text mining).
//!
//! Fonts: DejaVu family from the system (present on virtually every Linux desktop);
//! if the full 4-style family isn't found we degrade to regular+bold only, and if
//! DejaVu is missing entirely we look in the bundled `fonts/` dir next to the app.

use crate::errors::{AppError, AppResult};
use crate::models::{Block, Document};
use crate::themes::theme_or_default;
use genpdf as gp;
use genpdf::elements::Paragraph;
use genpdf::style::{Color, Style};
use std::path::Path;

// ---------- export ----------

pub fn export_pdf(doc_title: &str, kind: &str, theme_id: &str, doc: &Document, out: &Path) -> AppResult<()> {
    let theme = theme_or_default(theme_id);
    let fonts = load_fonts()?;
    let mut docp = gp::Document::new(fonts);
    docp.set_title(doc_title.to_string());
    docp.set_line_spacing(1.35);

    let landscape = kind == "presentation";
    let mut decorator = gp::SimplePageDecorator::new();
    if landscape {
        // A4 landscape
        docp.set_paper_size(gp::Size::new(297f32, 210f32));
        decorator.set_margins(gp::Margins::trbl(18f32, 22f32, 18f32, 22f32));
    } else {
        docp.set_paper_size(gp::Size::new(210f32, 297f32));
        decorator.set_margins(gp::Margins::trbl(20f32, 20f32, 20f32, 20f32));
    }
    docp.set_page_decorator(decorator);

    let rgb = |hex: &str| -> Color {
        let h = hex.trim_start_matches('#');
        Color::Rgb(
            u8::from_str_radix(&h[0..2], 16).unwrap_or(0),
            u8::from_str_radix(&h[2..4], 16).unwrap_or(0),
            u8::from_str_radix(&h[4..6], 16).unwrap_or(0),
        )
    };

    let align = |a: gp::Alignment| a;
    let _ = align; // keep the mapping obvious

    let text_c = rgb(theme.colors.text);
    let muted_c = rgb(theme.colors.muted);
    let a1 = rgb(theme.colors.accent1);
    let a2 = rgb(theme.colors.accent2);

    // Title page
    docp.push(
        Paragraph::new(" ")
            .aligned(gp::Alignment::Left)
            .styled_string(doc_title.to_string(), Style::new().bold().with_font_size(if landscape { 30 } else { 24 }).with_color(text_c)),
    );
    if !doc.subtitle.is_empty() {
        docp.push(
            Paragraph::new(" ")
                .styled_string(doc.subtitle.clone(), Style::new().with_font_size(13).with_color(muted_c)),
        );
    }

    for (i, card) in doc.cards.iter().enumerate() {
        if i > 0 {
            docp.push(gp::elements::PageBreak::new());
        }
        if let Some(t) = card.title() {
            docp.push(
                Paragraph::new(" ")
                    .styled_string(t.to_string(), Style::new().bold().with_font_size(18).with_color(a1)),
            );
        }
        for b in &card.blocks {
            match b {
                Block::Heading { text, level } => {
                    docp.push(
                        Paragraph::new(" ").styled_string(
                            text.clone(),
                            Style::new().bold().with_font_size(match level {
                                1 => 16,
                                2 => 14,
                                _ => 12,
                            }).with_color(text_c),
                        ),
                    );
                }
                Block::Paragraph { md } => {
                    docp.push(
                        Paragraph::new(" ").styled_string(
                            crate::models::strip_inline_md(md),
                            Style::new().with_font_size(11).with_color(text_c),
                        ),
                    );
                }
                Block::Bullets { items } => {
                    let mut list = gp::elements::UnorderedList::new();
                    for it in items {
                        list.push(
                            Paragraph::new(" ").styled_string(
                                crate::models::strip_inline_md(it),
                                Style::new().with_font_size(11).with_color(text_c),
                            ),
                        );
                    }
                    docp.push(list);
                }
                Block::Numbered { items } => {
                    let mut list = gp::elements::OrderedList::new();
                    for it in items {
                        list.push(
                            Paragraph::new(" ").styled_string(
                                crate::models::strip_inline_md(it),
                                Style::new().with_font_size(11).with_color(text_c),
                            ),
                        );
                    }
                    docp.push(list);
                }
                Block::Quote { text, attribution } => {
                    let t = if attribution.is_empty() {
                        format!("“{text}”")
                    } else {
                        format!("“{text}” — {attribution}")
                    };
                    docp.push(
                        Paragraph::new(" ").styled_string(t, Style::new().italic().with_font_size(12).with_color(muted_c)),
                    );
                }
                Block::Code { code, .. } => {
                    docp.push(
                        Paragraph::new(" ").styled_string(code.clone(), Style::new().with_font_size(9).with_color(text_c)),
                    );
                }
                Block::Callout { variant, md } => {
                    docp.push(
                        Paragraph::new(" ").styled_string(
                            format!("[{}] {}", variant.to_uppercase(), crate::models::strip_inline_md(md)),
                            Style::new().with_font_size(11).with_color(a2),
                        ),
                    );
                }
                Block::Stats { items } => {
                    for s in items {
                        docp.push(
                            Paragraph::new(" ").styled_string(
                                s.value.clone(),
                                Style::new().bold().with_font_size(22).with_color(a1),
                            ),
                        );
                        docp.push(
                            Paragraph::new(" ").styled_string(
                                s.label.clone(),
                                Style::new().with_font_size(10).with_color(muted_c),
                            ),
                        );
                    }
                }
                Block::Image { alt, .. } => {
                    if !alt.is_empty() {
                        docp.push(
                            Paragraph::new(" ").styled_string(
                                format!("[{alt}]"),
                                Style::new().italic().with_font_size(9).with_color(muted_c),
                            ),
                        );
                    }
                }
                Block::Divider => {}
            }
        }
    }

    docp.render_to_file(out).map_err(|e| AppError::Office(format!("pdf render: {e}")))?;
    Ok(())
}

fn load_fonts() -> AppResult<gp::fonts::FontFamily<gp::fonts::FontData>> {
    let candidates = [
        "/usr/share/fonts/truetype/dejavu",
        "/usr/share/fonts/dejavu",
        "./fonts",
    ];
    let dir = candidates.iter().find(|d| Path::new(d).join("DejaVuSans.ttf").is_file());
    let dir = dir.ok_or_else(|| {
        AppError::ToolMissing(
            "DejaVu fonts not found — install fonts-dejavu-core (apt install fonts-dejavu-core) or copy the TTFs into ./fonts".into(),
        )
    })?;

    // Prefer the full 4-style family; degrade gracefully if oblique variants are absent.
    if let Ok(f) = gp::fonts::from_files(dir, "DejaVuSans", None) {
        return Ok(f);
    }
    let regular = gp::fonts::FontData::load(Path::new(dir).join("DejaVuSans.ttf"), None)
        .map_err(|e| AppError::ToolMissing(format!("cannot load DejaVuSans.ttf: {e}")))?;
    let bold = gp::fonts::FontData::load(Path::new(dir).join("DejaVuSans-Bold.ttf"), None)
        .map_err(|e| AppError::ToolMissing(format!("cannot load DejaVuSans-Bold.ttf: {e}")))?;
    Ok(gp::fonts::FontFamily {
        italic: regular.clone(),
        bold_italic: bold.clone(),
        regular,
        bold,
    })
}

// ---------- import ----------

pub fn import_pdf(bytes: &[u8]) -> AppResult<crate::office::ImportedDoc> {
    // pdf-extract can panic inside third-party CMap parsers on malformed PDFs;
    // run it inside a panic boundary so a bad PDF can never crash the server.
    let text = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(bytes))
        .map_err(|_| AppError::Import("this PDF uses a font encoding we could not read".into()))?
        .map_err(|e| AppError::Import(format!("cannot read PDF: {e}")))?;
    let text = text.lines().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n");
    if text.trim().is_empty() {
        return Err(AppError::Import(
            "no text found in this PDF — it may be a scanned image (OCR is not supported yet)".into(),
        ));
    }
    Ok(crate::office::import_from_text(&text, "document"))
}
