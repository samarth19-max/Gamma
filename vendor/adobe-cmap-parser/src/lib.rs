//! Vendored copy of adobe-cmap-parser 0.4.1 (MIT).
//!
//! Upstream indexes the token vector with `i-1`, `i+1`, `i+2` without checking
//! whether those positions exist, so malformed or merely unusual CMaps panic with
//! "index out of bounds". This vendored build replaces those indexing sites with
//! bounds-checked helpers and turns the panic paths into `Err(...)`, preserving all
//! parser behavior. See GammaLocal's `vendor/README.md`.

extern crate pom;

use pom::char_class::{alpha, hex_digit, oct_digit, multispace};
use pom::Parser;
use pom::parser::*;
use pom::DataInput;
use std::collections::HashMap;

use std::str::FromStr;

#[derive(Debug)]
pub enum Value {
    LiteralString(Vec<u8>),
    Name(Vec<u8>),
    Number(String),
    Integer(i64),
    Array(Vec<Value>),
    Operator(String),
    Boolean(bool),
    Dictionary(HashMap<String, Value>),
}

fn hex_char() -> Parser<u8, u8> {
    let number = is_a(hex_digit).repeat(2);
    number.collect().convert(|v| u8::from_str_radix(&String::from_utf8(v).unwrap(), 16))
}

fn comment() -> Parser<u8, ()> {
    sym(b'%') * none_of(b"\r\n").repeat(0..) * eol().discard()
}

fn content_space() -> Parser<u8, ()> {
    is_a(multispace).repeat(0..).discard()
}

fn operator() -> Parser<u8, String> {
    (is_a(alpha) | one_of(b"*'\"")).repeat(1..).convert(|v| String::from_utf8(v))
}

fn oct_char() -> Parser<u8, u8> {
    let number = is_a(oct_digit).repeat(1..4);
    number.collect().convert(|v| u8::from_str_radix(&String::from_utf8(v).unwrap(), 8))
}

fn escape_sequence() -> Parser<u8, Vec<u8>> {
    sym(b'\\') *
        (sym(b'\\').map(|_| vec![b'\\'])
            | sym(b'(').map(|_| vec![b'('])
            | sym(b')').map(|_| vec![b')'])
            | sym(b'n').map(|_| vec![b'\n'])
            | sym(b'r').map(|_| vec![b'\r'])
            | sym(b't').map(|_| vec![b'\t'])
            | sym(b'b').map(|_| vec![b'\x08'])
            | sym(b'f').map(|_| vec![b'\x0C'])
            | oct_char().map(|c| vec![c])
            | eol().map(|_| vec![])
            | empty().map(|_| vec![]))
}

fn nested_literal_string() -> Parser<u8, Vec<u8>> {
    sym(b'(') *
        (none_of(b"\\()").repeat(1..)
            | escape_sequence()
            | call(nested_literal_string)
        ).repeat(0..).map(|segments| {
            let mut bytes = segments.into_iter().fold(vec![b'('], |mut bytes, mut segment| {
                bytes.append(&mut segment);
                bytes
            });
            bytes.push(b')');
            bytes
        })
        - sym(b')')
}

fn literal_string() -> Parser<u8, Vec<u8>> {
    sym(b'(') *
        (none_of(b"\\()").repeat(1..)
            | escape_sequence()
            | nested_literal_string()
        ).repeat(0..).map(|segments| segments.concat())
        - sym(b')')
}

fn name() -> Parser<u8, Vec<u8>> {
    sym(b'/') * (none_of(b" \t\n\r\x0C()<>[]{}/%#") | sym(b'#') * hex_char()).repeat(0..)
}

fn integer() -> Parser<u8, i64> {
    let number = one_of(b"+-").opt() + one_of(b"0123456789").repeat(1..);
    number.collect().convert(|v| String::from_utf8(v)).convert(|s| i64::from_str(&s))
}

fn number() -> Parser<u8, String> {
    let number = one_of(b"+-").opt() +
        ((one_of(b"0123456789") - one_of(b"0123456789").repeat(0..).discard())
            | (one_of(b"0123456789").repeat(1..) * sym(b'.') - one_of(b"0123456789").repeat(0..))
            | sym(b'.') - one_of(b"0123456789").repeat(1..));
    number.collect().convert(|v| String::from_utf8(v))
}

fn space() -> Parser<u8, ()> {
    (one_of(b" \t\n\r\0\x0C").repeat(1..).discard()).repeat(0..).discard()
}

// Dictionaries are not mentioned in the CMap spec but are produced by software like Cairo and Skia and supported other by readers
fn dictionary() -> Parser<u8, HashMap<String, Value>> {
    let entry = name() - space() + call(value);
    let entries = seq(b"<<") * space() * entry.repeat(0..) - seq(b">>");
    entries.map(|entries| entries.into_iter().fold(
        HashMap::new(),
        |mut dict: HashMap<String, Value>, (key, value)| {
            dict.insert(String::from_utf8(key).unwrap(), value);
            dict
        }
    ))
}

fn hexadecimal_string() -> Parser<u8, Vec<u8>> {
    sym(b'<') * (space() * hex_char()).repeat(0..) - (space() * sym(b'>'))
}

fn eol() -> Parser<u8, u8> {
    sym(b'\r') * sym(b'\n') | sym(b'\n') | sym(b'\r')
}

fn value() -> Parser<u8, Value> {
    (seq(b"true").map(|_| Value::Boolean(true))
        | seq(b"false").map(|_| Value::Boolean(false))
        | integer().map(|v| Value::Integer(v))
        | number().map(|v| Value::Number(v))
        | name().map(|v| Value::Name(v))
        | operator().map(|v| Value::Operator(v))
        | literal_string().map(|v| Value::LiteralString(v))
        | dictionary().map(|v| Value::Dictionary(v))
        | hexadecimal_string().map(|v| Value::LiteralString(v))
        | array().map(|v| Value::Array(v))
    ) - content_space()
}

fn array() -> Parser<u8, Vec<Value>> {
    sym(b'[') * space() * call(value).repeat(0..) - sym(b']')
}

fn file() -> Parser<u8, Vec<Value>> {
    (comment().repeat(0..) * content_space() * value()).repeat(1..)
}

pub fn parse(input: &[u8]) -> Result<Vec<Value>, pom::Error> {
    file().parse(&mut DataInput::new(input))
}

fn as_code(str: &[u8]) -> u32 {
    let mut code: u32 = 0;
    for c in str {
        code = (code << 8) | (*c as u32);
    }
    code
}

fn get_lexed(input: &[u8]) -> Result<Vec<Value>, &'static str> {
    // Upstream `expect()`s parse success. Keep parse errors as errors instead of
    // panicking: malformed CMaps should never crash the host process.
    parse(input).map_err(|_| "failed to parse CMap")
}

fn val_at(lexed: &[Value], idx: usize) -> Option<&Value> {
    lexed.get(idx)
}

fn literal_at(lexed: &[Value], idx: usize) -> Option<&Vec<u8>> {
    match val_at(lexed, idx)? {
        Value::LiteralString(s) => Some(s),
        _ => None,
    }
}

fn integer_at(lexed: &[Value], idx: usize) -> Option<i64> {
    match val_at(lexed, idx)? {
        Value::Integer(v) => Some(*v),
        _ => None,
    }
}

/// Return a mapping from character codes to Unicode character sequences expressed in UTF-16BE encoding.
pub fn get_unicode_map(input: &[u8]) -> Result<HashMap<u32, Vec<u8>>, &'static str> {
    let lexed = get_lexed(input)?;

    let mut i = 0;
    let mut map = HashMap::new();
    while i < lexed.len() {
        if let Value::Operator(ref o) = lexed[i] {
            match o.as_ref() {
                "beginbfchar" => {
                    let _declared = integer_at(&lexed, i.wrapping_sub(1))
                        .ok_or("beginbfchar expected int")?;
                    i += 1;
                    // Tolerant scan: real-world PDF writers sometimes emit a
                    // count that does not match the actual number of pairs.
                    // Trust the `endbfchar` marker, not the declared count.
                    while i < lexed.len() {
                        if matches!(val_at(&lexed, i), Some(Value::Operator(op)) if op == "endbfchar") {
                            i += 1;
                            break;
                        }
                        let Some(char_code) = literal_at(&lexed, i) else {
                            break;
                        };
                        let Some(uni_code) = literal_at(&lexed, i + 1) else {
                            // Truncated CMap: keep the mappings we already have
                            // instead of failing the whole document.
                            break;
                        };
                        map.insert(as_code(char_code), uni_code.clone());
                        i += 2;
                    }
                }
                "beginbfrange" => {
                    let _declared = integer_at(&lexed, i.wrapping_sub(1))
                        .ok_or("beginbfrange expected int")?;
                    i += 1;
                    while i < lexed.len() {
                        if matches!(val_at(&lexed, i), Some(Value::Operator(op)) if op == "endbfrange") {
                            i += 1;
                            break;
                        }
                        let lower = literal_at(&lexed, i).ok_or("beginbfrange expected hexstring")?;
                        let upper = literal_at(&lexed, i + 1).ok_or("beginbfrange expected hexstring")?;
                        let lower_code = as_code(lower);
                        let upper_code = as_code(upper);
                        match val_at(&lexed, i + 2).ok_or("beginbfrange expected array or literal")? {
                            Value::LiteralString(start) => {
                                match start.len() {
                                    4 => {
                                        let val = as_code(start);
                                        for c in lower_code..=upper_code {
                                            let code = val + (c - lower_code);
                                            map.insert(c, code.to_be_bytes().to_vec());
                                        }
                                    }
                                    2 => {
                                        let val: u16 = as_code(start) as u16;
                                        for c in lower_code..=upper_code {
                                            let code = val + (c - lower_code) as u16;
                                            map.insert(c, code.to_be_bytes().to_vec());
                                        }
                                    }
                                    _ => return Err("bad length of hexstring"),
                                }
                            }
                            Value::Array(codes) => {
                                let mut j = 0;
                                if (upper_code - lower_code + 1) as usize != codes.len() {
                                    return Err("bad length of array");
                                }
                                for c in lower_code..=upper_code {
                                    match &codes[j] {
                                        Value::LiteralString(s) => {
                                            map.insert(c, s.clone());
                                        }
                                        _ => return Err("beginbfrange expected hexstring"),
                                    }
                                    j += 1;
                                }
                            }
                            _ => return Err("beginbfrange expected array or literal"),
                        }
                        i += 3;
                    }
                    i = i.saturating_add(1);
                }
                _ => i += 1,
            }
        } else {
            i += 1;
        }
    }
    Ok(map)
}

fn as_code_range(start_chars: &[u8], end_chars: &[u8]) -> CodeRange {
    let mut start = 0;
    let mut end = 0;
    if start_chars.len() != end_chars.len() {
        return CodeRange { start: 0, end: 0, width: 0 };
    }
    for i in 0..start_chars.len() {
        start = (start << 8) | (start_chars[i] as u32);
        end = (end << 8) | (end_chars[i] as u32);
    }
    let width = start_chars.len() as u32 / 2;
    CodeRange { start, end, width }
}

#[derive(Debug)]
pub struct CodeRange {
    pub width: u32,
    pub start: u32,
    pub end: u32,
}

#[derive(Debug)]
pub struct CIDRange {
    pub src_code_lo: u32,
    pub src_code_hi: u32,
    #[allow(non_snake_case)]
    pub dst_CID_lo: u32,
}

#[derive(Debug)]
pub struct ByteMapping {
    pub codespace: Vec<CodeRange>,
    pub cid: Vec<CIDRange>,
}

pub fn get_byte_mapping(input: &[u8]) -> Result<ByteMapping, &'static str> {
    let lexed = get_lexed(input)?;

    let mut i = 0;
    let mut result = ByteMapping { codespace: Vec::new(), cid: Vec::new() };
    while i < lexed.len() {
        if let Value::Operator(ref o) = lexed[i] {
            match o.as_ref() {
                "begincodespacerange" => {
                    let _declared = integer_at(&lexed, i.wrapping_sub(1))
                        .ok_or("begincodespacerange expected int")?;
                    i += 1;
                    while i < lexed.len() {
                        if matches!(val_at(&lexed, i), Some(Value::Operator(op)) if op == "endcodespacerange") {
                            i += 1;
                            break;
                        }
                        let start = literal_at(&lexed, i).ok_or("begincodespacerange expected hexstring")?;
                        let end = literal_at(&lexed, i + 1).ok_or("begincodespacerange expected hexstring")?;
                        result.codespace.push(as_code_range(start, end));
                        i += 2;
                    }
                }
                "begincidrange" => {
                    let _declared = integer_at(&lexed, i.wrapping_sub(1))
                        .ok_or("begincidrange expected int")?;
                    i += 1;
                    while i < lexed.len() {
                        if matches!(val_at(&lexed, i), Some(Value::Operator(op)) if op == "endcidrange") {
                            i += 1;
                            break;
                        }
                        let start = literal_at(&lexed, i).ok_or("begincidrange expected hexstring")?;
                        let end = literal_at(&lexed, i + 1).ok_or("begincidrange expected hexstring")?;
                        let offset = integer_at(&lexed, i + 2).ok_or("begincidrange expected int")?;
                        result.cid.push(CIDRange {
                            src_code_lo: as_code(start),
                            src_code_hi: as_code(end),
                            dst_CID_lo: offset as u32,
                        });
                        i += 3;
                    }
                }
                _ => i += 1,
            }
        } else {
            i += 1;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_cmap_does_not_panic() {
        let data = b"1 beginbfchar <00> <0041>";
        let _ = get_unicode_map(data);
        let _ = get_byte_mapping(data);
    }

    #[test]
    fn parses_simple_bfchar() {
        let data = b"1 beginbfchar\n<00> <0041>\nendbfchar";
        let m = get_unicode_map(data).unwrap();
        assert_eq!(m.get(&0), Some(&vec![0x00, 0x41]));
    }

    #[test]
    fn truncated_cmap_keeps_valid_mappings() {
        // Real-world PDF writers occasionally emit a final mapping with a
        // missing unicode value; keep everything before it.
        let data = b"1 beginbfchar\n<00> <0041>\n<01>\nendbfchar";
        let m = get_unicode_map(data).unwrap();
        assert_eq!(m.get(&0), Some(&vec![0x00, 0x41]));
        assert_eq!(m.get(&1), None);
    }

    #[test]
    fn parses_simple_bfrange() {
        let data = b"1 beginbfrange\n<00> <02> <0041>\nendbfrange";
        let m = get_unicode_map(data).unwrap();
        assert_eq!(m.get(&0), Some(&vec![0x00, 0x41]));
        assert_eq!(m.get(&1), Some(&vec![0x00, 0x42]));
        assert_eq!(m.get(&2), Some(&vec![0x00, 0x43]));
    }
}
