//! Native PPTX writer — a complete OOXML presentation generator in pure Rust
//! (zip + XML templates). Renders cards → 16:9 slides with theme colors.
//!
//! Design: presentation.xml with sldIdLst, one slide master + blank layout +
//! theme, and plain text-box shapes (explicit geometry, no placeholder binding
//! → renders identically in PowerPoint, LibreOffice, Keynote and Google Slides).

use crate::errors::{AppError, AppResult};
use crate::models::{Block, Card, Document};
use crate::themes::{theme_or_default, Theme};
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

// Page geometry: 16:9 → 33.87cm × 19.05cm (in EMU: 1cm = 360000)
const PAGE_W_CM: f64 = 33.87;
const PAGE_H_CM: f64 = 19.05;
const EMU_PER_CM: f64 = 360000.0;

pub fn write_pptx(doc_title: &str, theme_id: &str, doc: &Document, out: &Path) -> AppResult<()> {
    let theme = theme_or_default(theme_id);
    let slides: Vec<String> = build_slides(doc_title, doc, theme);

    let file = std::fs::File::create(out).map_err(AppError::Io)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    add_file(&mut zip, options, "[Content_Types].xml", &content_types(slides.len()))?;
    add_file(&mut zip, options, "_rels/.rels", ROOT_RELS)?;
    add_file(&mut zip, options, "ppt/presentation.xml", &presentation_xml(slides.len()))?;
    add_file(&mut zip, options, "ppt/_rels/presentation.xml.rels", &presentation_rels(slides.len()))?;
    add_file(&mut zip, options, "ppt/slideMasters/slideMaster1.xml", MASTER_XML)?;
    add_file(&mut zip, options, "ppt/slideMasters/_rels/slideMaster1.xml.rels", MASTER_RELS)?;
    add_file(&mut zip, options, "ppt/slideLayouts/slideLayout1.xml", LAYOUT_XML)?;
    add_file(&mut zip, options, "ppt/slideLayouts/_rels/slideLayout1.xml.rels", LAYOUT_RELS)?;
    add_file(&mut zip, options, "ppt/theme/theme1.xml", &theme_xml(theme))?;
    for (i, sxml) in slides.iter().enumerate() {
        add_file(&mut zip, options, &format!("ppt/slides/slide{}.xml", i + 1), sxml)?;
    }
    zip.finish().map_err(|e| AppError::Office(e.to_string()))?;
    Ok(())
}

fn add_file(zip: &mut ZipWriter<std::fs::File>, options: SimpleFileOptions, name: &str, content: &str) -> AppResult<()> {
    zip.start_file(name, options)
        .map_err(|e| AppError::Office(format!("zip: {e}")))?;
    zip.write_all(content.as_bytes()).map_err(AppError::Io)?;
    Ok(())
}

// ---------- slide composition ----------

struct Para {
    text: String,
    size_pt: u32,
    bold: bool,
    italic: bool,
    color: String,
    align: &'static str, // l | ctr | r
    space_before_pt: u32,
}

struct Shape {
    x_cm: f64,
    y_cm: f64,
    w_cm: f64,
    h_cm: f64,
    fill: Option<String>,
    paras: Vec<Para>,
    vcenter: bool,
}

fn emu(cm: f64) -> i64 {
    (cm * EMU_PER_CM) as i64
}

fn build_slides(doc_title: &str, doc: &Document, theme: &Theme) -> Vec<String> {
    let mut slides = Vec::new();

    for (_i, card) in doc.cards.iter().enumerate() {
        let mut shapes: Vec<Shape> = Vec::new();

        // Background accent treatment
        match card.layout.as_str() {
            "cover" | "statement" | "quote" => {
                shapes.push(Shape {
                    x_cm: 0.0, y_cm: PAGE_H_CM - 1.1, w_cm: PAGE_W_CM, h_cm: 1.1,
                    fill: Some(theme.colors.accent1.to_string()),
                    paras: vec![], vcenter: false,
                });
            }
            _ => {
                shapes.push(Shape {
                    x_cm: 2.2, y_cm: 4.05, w_cm: 4.0, h_cm: 0.14,
                    fill: Some(theme.colors.accent2.to_string()),
                    paras: vec![], vcenter: false,
                });
            }
        }

        let body_cm_x = 2.2;
        let body_w = PAGE_W_CM - 4.4;

        match card.layout.as_str() {
            "cover" => {
                let title = card.title().unwrap_or(doc_title);
                shapes.push(Shape {
                    x_cm: body_cm_x, y_cm: 6.2, w_cm: body_w, h_cm: 5.5,
                    fill: None, vcenter: true,
                    paras: vec![
                        Para {
                            text: title.to_string(), size_pt: 4000, bold: true, italic: false,
                            color: theme.colors.text.into(), align: "l", space_before_pt: 0,
                        },
                        Para {
                            text: doc.subtitle.clone(), size_pt: 1800, bold: false, italic: false,
                            color: theme.colors.muted.into(), align: "l", space_before_pt: 1200,
                        },
                    ],
                });
            }
            "statement" => {
                let text = card.body_text();
                shapes.push(Shape {
                    x_cm: 3.5, y_cm: 5.5, w_cm: PAGE_W_CM - 7.0, h_cm: 7.0,
                    fill: None, vcenter: true,
                    paras: vec![Para {
                        text, size_pt: 2800, bold: false, italic: false,
                        color: theme.colors.text.into(), align: "ctr", space_before_pt: 0,
                    }],
                });
            }
            "quote" => {
                let (text, attr) = quote_parts(card);
                shapes.push(Shape {
                    x_cm: 3.5, y_cm: 4.5, w_cm: PAGE_W_CM - 7.0, h_cm: 9.0,
                    fill: None, vcenter: true,
                    paras: vec![
                        Para {
                            text: format!("“{text}”"), size_pt: 2400, bold: false, italic: true,
                            color: theme.colors.text.into(), align: "ctr", space_before_pt: 0,
                        },
                        Para {
                            text: attr, size_pt: 1400, bold: false, italic: false,
                            color: theme.colors.muted.into(), align: "ctr", space_before_pt: 1000,
                        },
                    ],
                });
            }
            "stats" => {
                if let Some(t) = card.title() {
                    shapes.push(Shape {
                        x_cm: body_cm_x, y_cm: 1.6, w_cm: body_w, h_cm: 1.8,
                        fill: None, vcenter: false,
                        paras: vec![Para {
                            text: t.to_string(), size_pt: 2600, bold: true, italic: false,
                            color: theme.colors.text.into(), align: "l", space_before_pt: 0,
                        }],
                    });
                }
                let mut paras = Vec::new();
                for b in &card.blocks {
                    if let Block::Stats { items } = b {
                        for s in items {
                            paras.push(Para {
                                text: s.value.clone(), size_pt: 3600, bold: true, italic: false,
                                color: theme.colors.accent1.into(), align: "l", space_before_pt: 1400,
                            });
                            paras.push(Para {
                                text: s.label.clone(), size_pt: 1400, bold: false, italic: false,
                                color: theme.colors.muted.into(), align: "l", space_before_pt: 200,
                            });
                        }
                    }
                }
                shapes.push(Shape {
                    x_cm: body_cm_x + 0.6, y_cm: 4.6, w_cm: body_w - 1.2, h_cm: 12.0,
                    fill: None, vcenter: true, paras,
                });
            }
            _ => {
                // generic: title + body (bullets/paragraphs)
                if let Some(t) = card.title() {
                    shapes.push(Shape {
                        x_cm: body_cm_x, y_cm: 1.6, w_cm: body_w, h_cm: 1.9,
                        fill: None, vcenter: false,
                        paras: vec![Para {
                            text: t.to_string(), size_pt: 2600, bold: true, italic: false,
                            color: theme.colors.text.into(), align: "l", space_before_pt: 0,
                        }],
                    });
                }
                shapes.push(Shape {
                    x_cm: body_cm_x, y_cm: 4.6, w_cm: body_w, h_cm: 12.5,
                    fill: None, vcenter: false,
                    paras: body_paras(card, theme),
                });
            }
        }

        slides.push(slide_xml(&bg_fill(card, theme), &shapes));
    }

    if slides.is_empty() {
        // graceful: never produce an empty deck
        slides.push(slide_xml(
            &theme.colors.surface,
            &[Shape {
                x_cm: 2.2, y_cm: 6.0, w_cm: PAGE_W_CM - 4.4, h_cm: 5.0,
                fill: None, vcenter: true,
                paras: vec![Para {
                    text: doc_title.to_string(), size_pt: 3600, bold: true, italic: false,
                    color: theme.colors.text.into(), align: "l", space_before_pt: 0,
                }],
            }],
        ));
    }
    slides
}

fn quote_parts(card: &Card) -> (String, String) {
    for b in &card.blocks {
        if let Block::Quote { text, attribution } = b {
            return (text.clone(), attribution.clone());
        }
    }
    (card.body_text(), String::new())
}

fn bg_fill(card: &Card, theme: &Theme) -> String {
    match card.layout.as_str() {
        "cover" => theme.colors.surface,
        _ => theme.colors.surface,
    }
    .to_string()
}

fn body_paras(card: &Card, theme: &Theme) -> Vec<Para> {
    let mut paras = Vec::new();
    let title = card.title().map(|t| t.to_string());
    for (idx, b) in card.blocks.iter().enumerate() {
        match b {
            Block::Heading { text, .. } => {
                // Skip the leading heading when it is the slide title (rendered in
                // the title shape by the caller) to avoid duplicate text.
                if idx == 0 && title.as_deref() == Some(text.as_str()) {
                    continue;
                }
                paras.push(Para {
                    text: text.clone(), size_pt: 1800, bold: true, italic: false,
                    color: theme.colors.accent1.into(), align: "l", space_before_pt: 600,
                })
            }
            Block::Paragraph { md } => paras.push(Para {
                text: crate::models::strip_inline_md(md), size_pt: 1600, bold: false, italic: false,
                color: theme.colors.text.into(), align: "l", space_before_pt: 400,
            }),
            Block::Bullets { items } => {
                for it in items {
                    paras.push(Para {
                        text: format!("•  {}", crate::models::strip_inline_md(it)),
                        size_pt: 1600, bold: false, italic: false,
                        color: theme.colors.text.into(), align: "l", space_before_pt: 300,
                    });
                }
            }
            Block::Numbered { items } => {
                for (n, it) in items.iter().enumerate() {
                    paras.push(Para {
                        text: format!("{}.  {}", n + 1, crate::models::strip_inline_md(it)),
                        size_pt: 1600, bold: false, italic: false,
                        color: theme.colors.text.into(), align: "l", space_before_pt: 300,
                    });
                }
            }
            Block::Quote { text, attribution } => paras.push(Para {
                text: format!("“{}”{}", text, if attribution.is_empty() { String::new() } else { format!(" — {attribution}") }),
                size_pt: 1600, bold: false, italic: true,
                color: theme.colors.muted.into(), align: "l", space_before_pt: 400,
            }),
            Block::Code { code, .. } => paras.push(Para {
                text: code.clone(), size_pt: 1300, bold: false, italic: false,
                color: theme.colors.text.into(), align: "l", space_before_pt: 400,
            }),
            Block::Callout { variant, md } => paras.push(Para {
                text: format!("[{}] {}", variant.to_uppercase(), crate::models::strip_inline_md(md)),
                size_pt: 1500, bold: false, italic: false,
                color: theme.colors.accent2.into(), align: "l", space_before_pt: 400,
            }),
            Block::Stats { items } => {
                for s in items {
                    paras.push(Para {
                        text: format!("{}  {}", s.value, s.label),
                        size_pt: 2000, bold: true, italic: false,
                        color: theme.colors.accent1.into(), align: "l", space_before_pt: 500,
                    });
                }
            }
            Block::Image { alt, .. } => {
                if !alt.is_empty() {
                    paras.push(Para {
                        text: format!("[{alt}]"), size_pt: 1300, bold: false, italic: true,
                        color: theme.colors.muted.into(), align: "l", space_before_pt: 400,
                    });
                }
            }
            Block::Divider => {}
        }
    }
    paras
}

fn slide_xml(bg: &str, shapes: &[Shape]) -> String {
    let mut sp_tree = String::new();
    for s in shapes {
        sp_tree.push_str(&shape_xml(s));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="{bg}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="12192000" cy="6858000"/></a:xfrm></p:grpSpPr>
{sp_tree}
</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#
    )
}

fn shape_xml(s: &Shape) -> String {
    let id = 2 + (s.x_cm * 1000.0) as i64; // stable unique-enough ids
    let fill_xml = match &s.fill {
        Some(c) => format!("<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>", c.trim_start_matches('#')),
        None => "<a:noFill/>".to_string(),
    };
    let anchor = if s.vcenter { "ctr" } else { "t" };
    let mut body = String::new();
    for p in &s.paras {
        let rpr = format!(
            "<a:rPr lang=\"en-US\" sz=\"{}\"{}{} dirty=\"0\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:rPr>",
            p.size_pt,
            if p.bold { " b=\"1\"" } else { "" },
            if p.italic { " i=\"1\"" } else { "" },
            p.color.trim_start_matches('#')
        );
        body.push_str(&format!(
            "<a:p><a:pPr algn=\"{}\"><a:spcBef><a:spcPts val=\"{}\"/></a:spcBef></a:pPr>{}<a:t>{}</a:t></a:p>",
            p.align,
            p.space_before_pt * 100,
            rpr,
            crate::models::xml_escape(&p.text)
        ));
    }
    if s.paras.is_empty() {
        body = "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>".into();
    }
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="shape{id}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>
<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{fill_xml}<a:ln><a:noFill/></a:ln></p:spPr>
<p:txBody><a:bodyPr wrap="square" anchor="{anchor}"><a:normAutofit/></a:bodyPr><a:lstStyle/>{body}</p:txBody></p:sp>"#,
        id = id,
        x = emu(s.x_cm),
        y = emu(s.y_cm),
        cx = emu(s.w_cm),
        cy = emu(s.h_cm),
    )
}

// ---------- package plumbing ----------

fn content_types(n_slides: usize) -> String {
    let mut overrides = String::new();
    for i in 1..=n_slides {
        overrides.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
{overrides}
</Types>"#
    )
}

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
</Relationships>"#;

fn presentation_xml(n: usize) -> String {
    let mut sld_ids = String::new();
    for i in 0..n {
        sld_ids.push_str(&format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + i, i + 2));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" saveSubsetFonts="1">
<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>
<p:sldIdLst>{sld_ids}</p:sldIdLst>
<p:sldSz cx="12192000" cy="6858000"/>
<p:notesSz cx="6858000" cy="9144000"/>
</p:presentation>"#
    )
}

fn presentation_rels(n: usize) -> String {
    let mut rels = String::from(
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>"#,
    );
    for i in 0..n {
        rels.push_str(&format!(
            r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{}.xml"/>"#,
            i + 2,
            i + 1
        ));
    }
    rels.push_str(&format!(
        r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#,
        n + 2
    ));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
    )
}

const MASTER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
<p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="12192000" cy="6858000"/></a:xfrm></p:grpSpPr>
</p:spTree></p:cSld>
<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
</p:sldMaster>"#;

const MASTER_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#;

const LAYOUT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1">
<p:cSld name="Blank"><p:spTree>
<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
<p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="12192000" cy="6858000"/></a:xfrm></p:grpSpPr>
</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#;

const LAYOUT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#;

fn theme_xml(theme: &Theme) -> String {
    let hex = |s: &str| s.trim_start_matches('#').to_uppercase();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="{name}">
<a:themeElements>
<a:clrScheme name="GammaLocal">
<a:dk1><a:srgbClr val="{TEXT}"/></a:dk1>
<a:lt1><a:srgbClr val="{SURFACE}"/></a:lt1>
<a:dk2><a:srgbClr val="{MUTED}"/></a:dk2>
<a:lt2><a:srgbClr val="{BG}"/></a:lt2>
<a:accent1><a:srgbClr val="{A1}"/></a:accent1>
<a:accent2><a:srgbClr val="{A2}"/></a:accent2>
<a:accent3><a:srgbClr val="{A3}"/></a:accent3>
<a:accent4><a:srgbClr val="{A1}"/></a:accent4>
<a:accent5><a:srgbClr val="{A2}"/></a:accent5>
<a:accent6><a:srgbClr val="{A3}"/></a:accent6>
<a:hlink><a:srgbClr val="{A1}"/></a:hlink>
<a:folHlink><a:srgbClr val="{A2}"/></a:folHlink>
</a:clrScheme>
<a:fontScheme name="GammaLocal">
<a:majorFont><a:latin typeface="{DISPLAY}"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
<a:minorFont><a:latin typeface="{BODY}"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>
</a:fontScheme>
<a:fmtScheme name="Office">
<a:fillStyleLst>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
</a:fillStyleLst>
<a:lnStyleLst>
<a:ln><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>
<a:ln><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>
<a:ln><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>
</a:lnStyleLst>
<a:effectStyleLst>
<a:effectStyle><a:effectLst/></a:effectStyle>
<a:effectStyle><a:effectLst/></a:effectStyle>
<a:effectStyle><a:effectLst/></a:effectStyle>
</a:effectStyleLst>
<a:bgFillStyleLst>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
</a:bgFillStyleLst>
</a:fmtScheme>
</a:themeElements>
</a:theme>"#,
        name = theme.name,
        TEXT = hex(theme.colors.text),
        SURFACE = hex(theme.colors.surface),
        MUTED = hex(theme.colors.muted),
        BG = hex(theme.colors.bg),
        A1 = hex(theme.colors.accent1),
        A2 = hex(theme.colors.accent2),
        A3 = hex(theme.colors.accent3),
        DISPLAY = theme.fonts.display.split('\'').nth(1).unwrap_or("Calibri"),
        BODY = theme.fonts.body.split('\'').nth(1).unwrap_or("Calibri"),
    )
}
