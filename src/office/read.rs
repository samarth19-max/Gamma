//! Office file readers — extract text from .docx/.pptx (zip + XML) in pure Rust.
//! Designed for import: tolerant of odd XML, extracts paragraphs in document order.

use crate::errors::{AppError, AppResult};
use std::io::Read;

/// Read a zip member to string.
fn read_member<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Option<String> {
    let mut f = zip.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

/// List members matching a prefix, sorted naturally (slide1, slide2, ... slide10).
fn members_matching<R: Read + std::io::Seek>(zip: &zip::ZipArchive<R>, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = zip
        .file_names()
        .filter(|n| n.starts_with(prefix) && n.ends_with(".xml") && !n.contains("_rels"))
        .map(|n| n.to_string())
        .collect();
    names.sort_by_key(|n| {
        let digits: String = n.chars().filter(|c| c.is_ascii_digit()).collect();
        digits.parse::<u32>().unwrap_or(0)
    });
    names
}

/// Extract text from a .docx: one line per paragraph.
pub fn docx_to_text(bytes: &[u8]) -> AppResult<String> {
    let cursor = std::io::Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(cursor).map_err(|e| AppError::Import(format!("bad docx: {e}")))?;
    let xml = read_member(&mut zip, "word/document.xml")
        .ok_or_else(|| AppError::Import("not a valid .docx (missing word/document.xml)".into()))?;
    let paras = docx_paragraph_texts(&xml);
    Ok(paras.join("\n"))
}

/// Extract text from a .pptx: slides separated by blank lines.
pub fn pptx_to_text(bytes: &[u8]) -> AppResult<String> {
    let cursor = std::io::Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(cursor).map_err(|e| AppError::Import(format!("bad pptx: {e}")))?;
    let slide_names = members_matching(&zip, "ppt/slides/slide");
    if slide_names.is_empty() {
        return Err(AppError::Import("not a valid .pptx (no slides found)".into()));
    }
    let mut out = String::new();
    for (i, name) in slide_names.iter().enumerate() {
        if i > 0 {
            out.push_str("\n\n");
        }
        if let Some(xml) = read_member(&mut zip, name) {
            // First text of the slide becomes the heading (usually the title placeholder)
            let texts = collect_texts(&xml, |tag| tag == "a:t");
            if let Some(first) = texts.first() {
                if !first.trim().is_empty() {
                    out.push_str(&format!("## {}\n", first.trim()));
                }
            }
            for t in texts.iter().skip(1) {
                let t = t.trim();
                if t.is_empty() {
                    continue;
                }
                out.push_str(&format!("- {t}\n"));
            }
        }
    }
    Ok(out)
}

/// Collect all <tag>…</tag> contents in order (regex, tolerant of attributes).
fn collect_texts(xml: &str, is_target: impl Fn(&str) -> bool + Copy) -> Vec<String> {
    let mut texts = Vec::new();
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        let Some(gt_rel) = rest[lt..].find('>') else { break };
        let gt = lt + gt_rel;
        let tag = &rest[lt + 1..gt];
        rest = &rest[gt + 1..];
        if tag.starts_with('/') || tag.ends_with('/') {
            continue;
        }
        let name: String = tag
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == '_')
            .collect();
        if !is_target(&name) {
            continue;
        }
        // find matching close tag
        let close = format!("</{name}>");
        if let Some(close_rel) = rest.find(&close) {
            let content = &rest[..close_rel];
            texts.push(decode_entities(content));
            rest = &rest[close_rel + close.len()..];
        }
    }
    texts
}

fn decode_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

// The docx path uses collect_texts per paragraph via a split on <w:p ...> boundaries.
pub fn docx_paragraph_texts(xml: &str) -> Vec<String> {
    let mut paras = Vec::new();
    for seg in split_paragraphs(xml, "<w:p", "</w:p>") {
        let texts = collect_texts(&seg, |t| t == "w:t");
        let joined = texts.join("").trim().to_string();
        if !joined.is_empty() {
            paras.push(joined);
        }
    }
    paras
}

fn split_paragraphs<'a>(xml: &'a str, open: &str, close: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(a) = rest.find(open) {
        let after = &rest[a..];
        // skip matches that are <w:pPr...> etc: ensure next char is '>' or ' ' or '/'
        let after_open = &after[open.len()..];
        let ok = after_open.starts_with('>') || after_open.starts_with(' ') || after_open.starts_with('/');
        if !ok {
            rest = &after[open.len()..];
            continue;
        }
        match after.find(close) {
            Some(b) => {
                out.push(&after[..b + close.len()]);
                rest = &after[b + close.len()..];
            }
            None => break,
        }
    }
    out
}
