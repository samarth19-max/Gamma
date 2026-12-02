//! Domain model: Gamma-style documents made of *cards*; each card holds typed *blocks*.
//!
//! The same document model renders as a presentation (16:9 cards), a document
//! (continuous flow) or a webpage (column layout) — exactly like Gamma's three modes.

use serde::{Deserialize, Serialize};

pub const KINDS: [&str; 3] = ["presentation", "document", "webpage"];
pub const KIND_PRESENTATION: &str = "presentation";
pub const KIND_DOCUMENT: &str = "document";
pub const KIND_WEBPAGE: &str = "webpage";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub cards: Vec<Card>,
    /// Visual style hint for AI visuals: "illustration" | "abstract" | "icons" | "none"
    #[serde(default = "default_visual_style")]
    pub visual_style: String,
}

fn default_visual_style() -> String {
    "illustration".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    #[serde(default)]
    pub layout: String, // see LAYOUTS
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// AI-generated SVG visual (sanitized) shown alongside the card content.
    #[serde(default)]
    pub visual: Option<String>,
    /// Speaker notes (presentations).
    #[serde(default)]
    pub notes: String,
}

/// Card layouts (Gamma parity subset)
pub const LAYOUTS: [&str; 10] = [
    "cover", "title-body", "bullets", "two-col", "image-left", "image-right", "quote", "stats",
    "statement", "blank",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Block {
    Heading {
        text: String,
        #[serde(default = "default_h2")]
        level: u8,
    },
    Paragraph {
        /// Markdown (inline subset: **bold**, *italic*, `code`)
        md: String,
    },
    Bullets {
        items: Vec<String>,
    },
    Numbered {
        items: Vec<String>,
    },
    Quote {
        text: String,
        #[serde(default)]
        attribution: String,
    },
    Code {
        #[serde(default)]
        lang: String,
        code: String,
    },
    Callout {
        #[serde(default = "default_callout_variant")]
        variant: String, // info | tip | warn
        md: String,
    },
    Stats {
        items: Vec<StatItem>,
    },
    Image {
        /// data: URL or sanitized external URL
        src: String,
        #[serde(default)]
        alt: String,
        #[serde(default)]
        caption: String,
    },
    Divider,
}

fn default_h2() -> u8 {
    2
}
fn default_callout_variant() -> String {
    "info".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatItem {
    pub value: String,
    pub label: String,
}

impl Document {
    pub fn new_card(id: &str) -> Card {
        Card { id: id.to_string(), layout: "title-body".into(), blocks: vec![], visual: None, notes: String::new() }
    }

    pub fn card_index(&self, card_id: &str) -> Option<usize> {
        self.cards.iter().position(|c| c.id == card_id)
    }

    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for card in &self.cards {
            out.push_str(&card.plain_text());
            out.push_str("\n\n");
        }
        out
    }
}

impl Card {
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for b in &self.blocks {
            match b {
                Block::Heading { text, .. } => out.push_str(text),
                Block::Paragraph { md } => out.push_str(md),
                Block::Bullets { items } | Block::Numbered { items } => {
                    for i in items {
                        out.push_str("- ");
                        out.push_str(i);
                        out.push('\n');
                    }
                }
                Block::Quote { text, .. } => out.push_str(text),
                Block::Code { code, .. } => out.push_str(code),
                Block::Callout { md, .. } => out.push_str(md),
                Block::Stats { items } => {
                    for s in items {
                        out.push_str(&s.value);
                        out.push(' ');
                        out.push_str(&s.label);
                        out.push('\n');
                    }
                }
                Block::Image { alt, .. } => out.push_str(alt),
                Block::Divider => {}
            }
            out.push('\n');
        }
        out.trim().to_string()
    }

    /// First heading-ish title for exports.
    pub fn title(&self) -> Option<&str> {
        self.blocks.iter().find_map(|b| match b {
            Block::Heading { text, .. } => Some(text.as_str()),
            _ => None,
        })
    }

    pub fn body_text(&self) -> String {
        // plain text without the first heading
        let mut out = String::new();
        let mut skipped_heading = false;
        for b in &self.blocks {
            if !skipped_heading {
                if let Block::Heading { .. } = b {
                    skipped_heading = true;
                    continue;
                }
            }
            match b {
                Block::Heading { text, .. } => out.push_str(text),
                Block::Paragraph { md } => out.push_str(md),
                Block::Bullets { items } => {
                    for i in items {
                        out.push_str("- ");
                        out.push_str(i);
                        out.push('\n');
                    }
                }
                Block::Numbered { items } => {
                    for (n, i) in items.iter().enumerate() {
                        out.push_str(&format!("{}. {}\n", n + 1, i));
                    }
                }
                Block::Quote { text, .. } => out.push_str(text),
                Block::Code { code, .. } => out.push_str(code),
                Block::Callout { md, .. } => out.push_str(md),
                Block::Stats { items } => {
                    for s in items {
                        out.push_str(&s.value);
                        out.push(' ');
                        out.push_str(&s.label);
                        out.push('\n');
                    }
                }
                Block::Image { alt, .. } => out.push_str(alt),
                Block::Divider => {}
            }
            out.push('\n');
        }
        out.trim().to_string()
    }
}

/// Inline markdown → plain text (for pptx/docx exports).
pub fn strip_inline_md(md: &str) -> String {
    let mut s = md.to_string();
    // remove images ![alt](url) -> alt
    s = regex::Regex::new(r"!\[([^\]]*)\]\([^)]*\)")
        .unwrap()
        .replace_all(&s, "$1")
        .to_string();
    // links [text](url) -> text
    s = regex::Regex::new(r"\[([^\]]+)\]\([^)]*\)")
        .unwrap()
        .replace_all(&s, "$1")
        .to_string();
    s = s.replace("**", "").replace('*', "").replace('`', "");
    s
}

/// Escape text for XML (pptx/docx/html builders).
pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
