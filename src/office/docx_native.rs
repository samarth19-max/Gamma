//! Native DOCX writer — minimal, spec-valid WordprocessingML in pure Rust.
//! Cards → styled Word document (Title, Subtitle, Headings, lists, quotes, code).

use crate::errors::{AppError, AppResult};
use crate::models::{Block, Document};
use crate::themes::theme_or_default;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

pub fn write_docx(doc_title: &str, theme_id: &str, doc: &Document, out: &Path) -> AppResult<()> {
    let theme = theme_or_default(theme_id);
    let body = build_body(doc_title, doc, &theme);

    let file = std::fs::File::create(out).map_err(AppError::Io)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    add_file(&mut zip, options, "[Content_Types].xml", CT_XML)?;
    add_file(&mut zip, options, "_rels/.rels", ROOT_RELS)?;
    add_file(&mut zip, options, "word/document.xml", &document_xml(&body))?;
    add_file(&mut zip, options, "word/styles.xml", &styles_xml(&theme))?;
    zip.finish().map_err(|e| AppError::Office(e.to_string()))?;
    Ok(())
}

fn add_file(zip: &mut ZipWriter<std::fs::File>, options: SimpleFileOptions, name: &str, content: &str) -> AppResult<()> {
    zip.start_file(name, options).map_err(|e| AppError::Office(format!("zip: {e}")))?;
    zip.write_all(content.as_bytes()).map_err(AppError::Io)?;
    Ok(())
}

#[derive(Clone)]
struct WPara {
    style: &'static str,
    text: String,
    align: Option<&'static str>,
}

fn build_body(doc_title: &str, doc: &Document, theme: &crate::themes::Theme) -> Vec<WPara> {
    let _ = theme;
    let mut paras: Vec<WPara> = Vec::new();
    paras.push(WPara { style: "Title", text: doc_title.to_string(), align: None });
    if !doc.subtitle.is_empty() {
        paras.push(WPara { style: "Subtitle", text: doc.subtitle.clone(), align: None });
    }

    for (i, card) in doc.cards.iter().enumerate() {
        if i > 0 {
            paras.push(WPara { style: "Divider", text: String::new(), align: None });
        }
        let mut first = true;
        for b in &card.blocks {
            match b {
                Block::Heading { text, level } => {
                    let style = match level {
                        1 => "Heading1",
                        2 => if first && card.title().is_some() { "Heading2" } else { "Heading2" },
                        _ => "Heading3",
                    };
                    paras.push(WPara { style, text: text.clone(), align: None });
                }
                Block::Paragraph { md } => {
                    paras.push(WPara { style: "Normal", text: crate::models::strip_inline_md(md), align: None });
                }
                Block::Bullets { items } => {
                    for it in items {
                        paras.push(WPara { style: "ListBullet", text: crate::models::strip_inline_md(it), align: None });
                    }
                }
                Block::Numbered { items } => {
                    for (n, it) in items.iter().enumerate() {
                        paras.push(WPara { style: "ListNumber", text: format!("{}. {}", n + 1, crate::models::strip_inline_md(it)), align: None });
                    }
                }
                Block::Quote { text, attribution } => {
                    let t = if attribution.is_empty() {
                        format!("“{text}”")
                    } else {
                        format!("“{text}” — {attribution}")
                    };
                    paras.push(WPara { style: "Quote", text: t, align: None });
                }
                Block::Code { code, .. } => {
                    for line in code.lines() {
                        paras.push(WPara { style: "Code", text: line.to_string(), align: None });
                    }
                }
                Block::Callout { variant, md } => {
                    paras.push(WPara { style: "Callout", text: format!("[{}] {}", variant.to_uppercase(), crate::models::strip_inline_md(md)), align: None });
                }
                Block::Stats { items } => {
                    for s in items {
                        paras.push(WPara { style: "StatValue", text: s.value.clone(), align: Some("left") });
                        paras.push(WPara { style: "StatLabel", text: s.label.clone(), align: Some("left") });
                    }
                }
                Block::Image { alt, .. } => {
                    if !alt.is_empty() {
                        paras.push(WPara { style: "Caption", text: alt.clone(), align: Some("center") });
                    }
                }
                Block::Divider => {}
            }
            first = false;
        }
    }
    paras
}

fn document_xml(paras: &[WPara]) -> String {
    let mut body = String::new();
    for p in paras {
        let jc = p.align.map(|a| format!("<w:jc w:val=\"{a}\"/>")).unwrap_or_default();
        let text = if p.text.is_empty() {
            String::new()
        } else {
            format!("<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>", crate::models::xml_escape(&p.text))
        };
        body.push_str(&format!(
            "<w:p><w:pPr><w:pStyle w:val=\"{style}\"/>{jc}</w:pPr>{text}</w:p>",
            style = p.style
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:body>{body}
<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>
</w:body></w:document>"#
    )
}

fn styles_xml(theme: &crate::themes::Theme) -> String {
    let hex = |s: &str| s.trim_start_matches('#').to_string();
    let text_c = hex(theme.colors.text);
    let muted_c = hex(theme.colors.muted);
    let a1 = hex(theme.colors.accent1);
    let a2 = hex(theme.colors.accent2);

    let style_def = |id: &str, name: &str, sz: u32, bold: bool, italic: bool, color: &str, before: u32, indent: bool, border: bool, mono: bool| {
        format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:pPr>{border_xml}{ind}<w:spacing w:before="{before}" w:after="120"/></w:pPr><w:rPr>{fonts}{b}{i}<w:color w:val="{color}"/><w:sz w:val="{sz}"/></w:rPr></w:style>"#,
            border_xml = if border { "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"4\" w:color=\"{a2}\"/></w:pBdr>".replace("{a2}", &a2) } else { String::new() },
            ind = if indent { "<w:ind w:left=\"432\"/>" } else { "" },
            fonts = if mono { "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/>" } else { "" },
            b = if bold { "<w:b/>" } else { "" },
            i = if italic { "<w:i/>" } else { "" },
        )
    };

    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/><w:color w:val="{TEXT}"/></w:rPr></w:rPrDefault></w:docDefaults>
{TITLE}
{SUBTITLE}
{H1}
{H2}
{H3}
{NORMAL}
{LB}
{LN}
{QUOTE}
{CODE}
{CALLOUT}
{SV}
{SL}
{CAPTION}
{DIVIDER}
</w:styles>"#,
        TEXT = text_c,
        TITLE = style_def("Title", "Title", 64, true, false, &text_c, 0, false, false, false),
        SUBTITLE = style_def("Subtitle", "Subtitle", 28, false, true, &muted_c, 60, false, false, false),
        H1 = style_def("Heading1", "heading 1", 40, true, false, &a1, 360, false, false, false),
        H2 = style_def("Heading2", "heading 2", 30, true, false, &text_c, 280, false, false, false),
        H3 = style_def("Heading3", "heading 3", 24, true, false, &text_c, 220, false, false, false),
        NORMAL = style_def("Normal", "Normal", 22, false, false, &text_c, 0, false, false, false),
        LB = style_def("ListBullet", "List Bullet", 22, false, false, &text_c, 60, true, false, false),
        LN = style_def("ListNumber", "List Number", 22, false, false, &text_c, 60, true, false, false),
        QUOTE = style_def("Quote", "Quote", 22, false, true, &muted_c, 160, true, false, false),
        CODE = style_def("Code", "Code", 19, false, false, &text_c, 40, true, false, true),
        CALLOUT = style_def("Callout", "Callout", 22, false, false, &a2, 160, true, false, false),
        SV = style_def("StatValue", "Stat Value", 44, true, false, &a1, 200, false, false, false),
        SL = style_def("StatLabel", "Stat Label", 20, false, false, &muted_c, 0, false, false, false),
        CAPTION = style_def("Caption", "Caption", 18, false, true, &muted_c, 60, false, false, false),
        DIVIDER = style_def("Divider", "Divider", 6, false, false, &muted_c, 120, false, false, false),
    )
}

const CT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;
