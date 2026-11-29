//! Markdown engine — shared by import (file → cards) and generation (LLM stream → blocks).
//!
//! Supports the block subset: #/##/### headings, paragraphs, `-` bullets, `1.` numbered,
//! `>` quotes, ``` fenced code, `---` dividers, and Gamma-style stat lines `**42%** label`.
//! Inline subset: **bold**, *italic*, `code`.

use crate::models::{Block, StatItem};

/// Split a markdown-ish text into cards at top-level `## ` headings.
/// `# ` (or the first paragraph) becomes the document title.
pub fn md_to_cards(md: &str) -> (Option<String>, Vec<Vec<Block>>) {
    let mut title: Option<String> = None;
    let mut cards: Vec<Vec<Block>> = Vec::new();
    let mut current: Vec<Block> = Vec::new();

    for raw in md.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_str_prefix("# ") {
            if title.is_none() && current.is_empty() {
                title = Some(rest.trim().to_string());
                continue;
            }
        }
        if let Some(rest) = trimmed.strip_str_prefix("## ") {
            if !current.is_empty() {
                cards.push(std::mem::take(&mut current));
            }
            current.push(Block::Heading { text: rest.trim().to_string(), level: 2 });
            continue;
        }
        if let Some(rest) = trimmed.strip_str_prefix("# ") {
            if !current.is_empty() {
                cards.push(std::mem::take(&mut current));
            }
            current.push(Block::Heading { text: rest.trim().to_string(), level: 2 });
            continue;
        }
        current.extend(parse_blocks(line));
    }
    if !current.is_empty() {
        cards.push(current);
    }
    (title, cards)
}

/// Parse a single markdown line stream into blocks. This is deliberately
/// line-based (works on both complete documents and streamed chunks).
pub fn parse_blocks(line: &str) -> Vec<Block> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return vec![];
    }

    // Stat line: **42%** of users report faster reviews
    if let Some(blocks) = parse_stat_line(trimmed) {
        return blocks;
    }

    if trimmed == "---" || trimmed == "***" || trimmed == "___" {
        return vec![Block::Divider];
    }

    if let Some(rest) = trimmed.strip_prefix("### ") {
        return vec![Block::Heading { text: rest.trim().to_string(), level: 3 }];
    }
    if let Some(rest) = trimmed.strip_prefix("## ") {
        return vec![Block::Heading { text: rest.trim().to_string(), level: 2 }];
    }
    if let Some(rest) = trimmed.strip_prefix("# ") {
        return vec![Block::Heading { text: rest.trim().to_string(), level: 2 }];
    }

    if let Some(rest) = trimmed.strip_prefix("> ") {
        return vec![Block::Quote { text: rest.trim().to_string(), attribution: String::new() }];
    }

    if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
        return vec![Block::Bullets { items: vec![trimmed[2..].trim().to_string()] }];
    }

    // numbered: "1. " ... (allow multi-digit)
    let bytes = trimmed.as_bytes();
    if bytes.len() > 2 && bytes[0].is_ascii_digit() {
        if let Some(pos) = trimmed.find(". ") {
            let all_digits = trimmed[..pos].bytes().all(|b| b.is_ascii_digit());
            if all_digits && pos <= 3 {
                return vec![Block::Numbered { items: vec![trimmed[pos + 2..].trim().to_string()] }];
            }
        }
    }

    // fenced code open/close handled by caller over full documents; a lone ``` is a divider-ish marker
    if trimmed.starts_with("```") {
        return vec![];
    }

    vec![Block::Paragraph { md: trimmed.to_string() }]
}

fn parse_stat_line(trimmed: &str) -> Option<Vec<Block>> {
    // Pattern: **<value>** <label>   (value contains a digit)
    let re = regex::Regex::new(r"^\*\*([^*]{1,12})\*\*\s+(.{1,80})$").ok()?;
    let caps = re.captures(trimmed)?;
    let value = caps.get(1)?.as_str().to_string();
    let label = caps.get(2)?.as_str().trim().to_string();
    if !value.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(vec![Block::Stats { items: vec![StatItem { value, label }] }])
}

/// Merge consecutive same-type list blocks into single Bullets/Numbered blocks.
pub fn coalesce(blocks: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::with_capacity(blocks.len());
    for b in blocks {
        match (&b, out.last_mut()) {
            (Block::Bullets { items }, Some(Block::Bullets { items: prev })) => {
                prev.extend(items.clone());
            }
            (Block::Numbered { items }, Some(Block::Numbered { items: prev })) => {
                prev.extend(items.clone());
            }
            (Block::Stats { items }, Some(Block::Stats { items: prev })) => {
                prev.extend(items.clone());
            }
            _ => out.push(b),
        }
    }
    out
}

/// Parse a full markdown document (already fenced-code aware) into blocks.
pub fn parse_document(md: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_buf = String::new();

    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_code {
                blocks.push(Block::Code { lang: std::mem::take(&mut code_lang), code: code_buf.trim_end().to_string() });
                code_buf = String::new();
                in_code = false;
            } else {
                in_code = true;
                code_lang = trimmed.trim_start_matches('`').trim().to_string();
            }
            continue;
        }
        if in_code {
            code_buf.push_str(line);
            code_buf.push('\n');
            continue;
        }
        blocks.extend(parse_blocks(line));
    }
    if in_code && !code_buf.is_empty() {
        blocks.push(Block::Code { lang: code_lang, code: code_buf.trim_end().to_string() });
    }
    coalesce(blocks)
}

/// Inline markdown → HTML (input is escaped first, so output is safe).
pub fn inline_md_html(md: &str) -> String {
    let esc = crate::models::xml_escape(md);
    let mut out = esc;
    // `code`
    out = regex::Regex::new(r"`([^`]+)`").unwrap().replace_all(&out, "<code>$1</code>").to_string();
    // **bold**
    out = regex::Regex::new(r"\*\*([^*]+)\*\*").unwrap().replace_all(&out, "<strong>$1</strong>").to_string();
    // *italic*
    out = regex::Regex::new(r"(?<!\*)\*([^*\s][^*]*)\*(?!\*)").unwrap().replace_all(&out, "<em>$1</em>").to_string();
    out
}

/// Strip inline markdown → HTML-safe plain text (no tags) for pptx/docx.
pub fn inline_md_plain(md: &str) -> String {
    crate::models::strip_inline_md(md)
}

// Tiny helper so the code reads cleanly above.
trait StripPrefixExt {
    fn strip_str_prefix(&self, p: &str) -> Option<&str>;
}
impl StripPrefixExt for str {
    fn strip_str_prefix(&self, p: &str) -> Option<&str> {
        self.strip_prefix(p)
    }
}
