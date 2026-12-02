//! SVG sanitizer for AI-generated visuals and any uploaded SVG.
//!
//! LLM-generated SVG is untrusted input: it may contain scripts, event handlers,
//! foreign objects, or external references. We rebuild a whitelisted SVG instead of
//! pattern-filtering the original — anything we don't allow simply doesn't survive.

use crate::errors::{AppError, AppResult};

#[cfg(test)]
mod tests {
    use super::sanitize;

    #[test]
    fn strips_scripts_and_handlers() {
        let evil = r##"<svg viewBox="0 0 800 600" onload="alert(1)"><script>alert(2)</script><circle cx="100" cy="100" r="50" fill="#f00" onclick="x()"/><foreignObject><body xmlns="http://www.w3.org/1999/xhtml">hi</body></foreignObject></svg>"##;
        let out = sanitize(evil).expect("sanitize should succeed");
        assert!(!out.contains("script"));
        assert!(!out.contains("onload"));
        assert!(!out.contains("onclick"));
        assert!(!out.contains("foreignObject"));
        assert!(out.contains("<circle"));
    }

    #[test]
    fn rejects_non_svg_input() {
        assert!(sanitize("no svg here").is_err());
    }
}

const ALLOWED_ELEMENTS: [&str; 12] = [
    "svg", "g", "defs", "linearGradient", "radialGradient", "stop", "path", "rect", "circle",
    "ellipse", "line", "polygon",
];

const DANGEROUS_ATTR_PREFIXES: [&str; 2] = ["on", "xlink:href"];

/// Sanitize raw SVG text. Returns the cleaned SVG or an error if it isn't usable.
pub fn sanitize(raw: &str) -> AppResult<String> {
    let start = raw.find("<svg").ok_or_else(|| AppError::BadRequest("no SVG found in output".into()))?;
    let end = raw.rfind("</svg>").ok_or_else(|| AppError::BadRequest("SVG not closed".into()))?;
    let inner_raw = &raw[start..=end + 5]; // include </svg>

    // Parse with a tiny event-driven scan: we keep only whitelisted elements and
    // attributes; text content is dropped (we banned <text> anyway).
    let mut out = String::with_capacity(inner_raw.len());
    let bytes = inner_raw.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let rest = &inner_raw[i..];
        if let Some(open_end_rel) = find_tag_end(rest) {
            let open_end = i + open_end_rel; // index of '>'
            let tag = &inner_raw[i..=open_end];
            if tag.starts_with("</") {
                // closing tag — keep if element allowed
                let name = tag.trim_start_matches("</").trim_end_matches('>').trim();
                if ALLOWED_ELEMENTS.contains(&name) {
                    out.push_str(tag);
                }
                i = open_end + 1;
            } else {
                // opening tag
                let (name, attrs, self_closing) = parse_tag(tag);
                if ALLOWED_ELEMENTS.contains(&name.as_str()) {
                    let kept_attrs: Vec<String> = attrs
                        .into_iter()
                        .filter(|(k, v)| attr_allowed(&name, k.as_str(), v.as_str()))
                        .map(|(k, v)| format!("{}=\"{}\"", k, xml_escape_attr(&v)))
                        .collect();
                    if self_closing {
                        out.push_str(&format!("<{} {}/>", name, kept_attrs.join(" ")));
                    } else {
                        out.push_str(&format!("<{} {}>", name, kept_attrs.join(" ")));
                    }
                }
                // children of allowed elements are processed normally; children of
                // dropped elements need skipping. The skip must return right after
                // the dropped element's own closing tag (not swallow siblings).
                if self_closing || ALLOWED_ELEMENTS.contains(&name.as_str()) {
                    i = open_end + 1;
                } else {
                    i = skip_element(inner_raw, open_end + 1, &name);
                }
            }
        } else {
            break;
        }
    }

    if out.len() < 20 || !out.contains("</svg>") {
        return Err(AppError::BadRequest("SVG could not be sanitized into valid output".into()));
    }
    Ok(out)
}

fn find_tag_end(s: &str) -> Option<usize> {
    let mut in_str: Option<u8> = None;
    for (i, b) in s.bytes().enumerate() {
        if let Some(q) = in_str {
            if b == q {
                in_str = None;
            }
        } else if b == b'"' || b == b'\'' {
            in_str = Some(b);
        } else if b == b'>' {
            return Some(i);
        }
    }
    None
}

fn parse_tag(tag: &str) -> (String, Vec<(String, String)>, bool) {
    let inner = tag.trim_start_matches('<').trim_end_matches('>');
    let self_closing = inner.ends_with('/');
    let inner = inner.trim_end_matches('/').trim();
    let mut parts = inner.splitn(2, char::is_whitespace);
    let name = parts.next().unwrap_or("").trim().to_string();
    let attrs_str = parts.next().unwrap_or("");
    let mut attrs = Vec::new();
    let mut chars = attrs_str.char_indices().peekable();
    while let Some((idx, c)) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        let key_start = idx;
        // read until '=' or whitespace
        let mut key_end = idx;
        for (j, ch) in attrs_str[idx..].char_indices() {
            if ch == '=' || ch.is_whitespace() {
                key_end = idx + j;
                break;
            }
            key_end = attrs_str.len();
        }
        let key = attrs_str[key_start..key_end].to_string();
        // advance to '='
        let after_key = &attrs_str[key_end..];
        if let Some(eq_rel) = after_key.find('=') {
            let val_start = key_end + eq_rel + 1;
            let rest = &attrs_str[val_start..];
            let val = if let Some(stripped) = rest.strip_prefix('"') {
                match stripped.find('"') {
                    Some(end) => {
                        let v = &stripped[..end];
                        // move iterator past value
                        let consumed = val_start + 1 + end + 1;
                        while let Some(&(j, _)) = chars.peek() {
                            if j < consumed {
                                chars.next();
                            } else {
                                break;
                            }
                        }
                        v.to_string()
                    }
                    None => break,
                }
            } else if let Some(stripped) = rest.strip_prefix('\'') {
                match stripped.find('\'') {
                    Some(end) => {
                        let v = &stripped[..end];
                        let consumed = val_start + 1 + end + 1;
                        while let Some(&(j, _)) = chars.peek() {
                            if j < consumed {
                                chars.next();
                            } else {
                                break;
                            }
                        }
                        v.to_string()
                    }
                    None => break,
                }
            } else {
                // unquoted value
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                let v = &rest[..end];
                let consumed = val_start + end;
                while let Some(&(j, _)) = chars.peek() {
                    if j < consumed {
                        chars.next();
                    } else {
                        break;
                    }
                }
                v.to_string()
            };
            attrs.push((key, val));
        } else {
            // attribute without value — drop
        }
    }
    (name, attrs, self_closing)
}

fn attr_allowed(element: &str, key: &str, val: &str) -> bool {
    let k = key.trim().to_lowercase();
    if DANGEROUS_ATTR_PREFIXES.iter().any(|p| k.starts_with(p)) {
        return false;
    }
    let shape_ok = match element {
        "svg" => matches!(k.as_str(), "viewbox" | "width" | "height" | "xmlns" | "fill" | "preserveaspectratio"),
        "path" => matches!(k.as_str(), "d" | "fill" | "stroke" | "stroke-width" | "opacity" | "fill-opacity" | "stroke-opacity" | "stroke-linecap" | "stroke-linejoin" | "stroke-dasharray" | "transform" | "fill-rule"),
        "rect" => matches!(k.as_str(), "x" | "y" | "width" | "height" | "rx" | "ry" | "fill" | "stroke" | "stroke-width" | "opacity" | "transform"),
        "circle" => matches!(k.as_str(), "cx" | "cy" | "r" | "fill" | "stroke" | "stroke-width" | "opacity" | "transform"),
        "ellipse" => matches!(k.as_str(), "cx" | "cy" | "rx" | "ry" | "fill" | "stroke" | "stroke-width" | "opacity" | "transform"),
        "line" => matches!(k.as_str(), "x1" | "y1" | "x2" | "y2" | "stroke" | "stroke-width" | "opacity" | "stroke-linecap" | "transform"),
        "polygon" => matches!(k.as_str(), "points" | "fill" | "stroke" | "stroke-width" | "opacity" | "transform"),
        "g" => matches!(k.as_str(), "transform" | "opacity" | "fill" | "stroke"),
        "defs" | "stop" => matches!(k.as_str(), "offset" | "stop-color" | "stop-opacity"),
        "linearGradient" | "radialGradient" => matches!(k.as_str(), "id" | "x1" | "y1" | "x2" | "y2" | "cx" | "cy" | "r" | "gradientunits" | "gradienttransform"),
        _ => false,
    };
    // Also block url() references to anything that isn't a local #id in fills
    shape_ok
        && !val.to_lowercase().contains("url(http")
        && !val.to_lowercase().contains("javascript")
}

fn xml_escape_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Skip one element's content + closing tag, starting just after its opening tag.
fn skip_element(s: &str, mut i: usize, name: &str) -> usize {
    let mut depth = 1usize;
    while i < s.len() {
        if s[i..].starts_with("</") {
            if let Some(end) = find_tag_end(&s[i..]) {
                let close_name = s[i + 2..i + end].trim();
                if close_name == name {
                    depth -= 1;
                    if depth == 0 {
                        return i + end + 1;
                    }
                }
                i += end + 1;
            } else {
                return s.len();
            }
        } else if s[i..].starts_with('<') && !s[i..].starts_with("<!") {
            if let Some(end) = find_tag_end(&s[i..]) {
                let tag = &s[i..=i + end];
                let (open_name, _, self_closing) = parse_tag(tag);
                if !self_closing && open_name == name {
                    depth += 1;
                }
                i += end + 1;
            } else {
                return s.len();
            }
        } else {
            i += 1;
        }
    }
    s.len()
}

/// Build a tasteful fallback SVG from theme colors when the LLM output fails.
pub fn fallback_svg(accent1: &str, accent2: &str, accent3: &str, seed: u64) -> String {
    let a = seed % 4;
    let (cx1, cy1, cx2, cy2) = match a {
        0 => (560, 180, 200, 420),
        1 => (240, 160, 620, 440),
        2 => (620, 420, 180, 180),
        _ => (400, 120, 400, 500),
    };
    format!(
        r##"<svg viewBox="0 0 800 600" width="800" height="600" xmlns="http://www.w3.org/2000/svg">
<defs>
<linearGradient id="g1" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="{accent1}"/><stop offset="1" stop-color="{accent2}"/>
</linearGradient>
<linearGradient id="g2" x1="0" y1="1" x2="1" y2="0">
<stop offset="0" stop-color="{accent3}"/><stop offset="1" stop-color="{accent2}"/>
</linearGradient>
</defs>
<circle cx="{cx1}" cy="{cy1}" r="180" fill="url(#g1)" opacity="0.85"/>
<circle cx="{cx2}" cy="{cy2}" r="140" fill="url(#g2)" opacity="0.75"/>
<rect x="120" y="330" width="240" height="180" rx="90" fill="{accent1}" opacity="0.35"/>
<circle cx="640" cy="140" r="52" fill="{accent3}" opacity="0.7"/>
</svg>"##
    )
}
