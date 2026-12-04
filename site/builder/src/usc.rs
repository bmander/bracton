//! The text of sections of the United States Code, from govinfo's pages, as paragraphs with their
//! cites.
//!
//! A paragraph is {"c": "(a)(2)(B)", "i": indentation, "h": 1 for a heading, "t": text}.

use regex::Regex;
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

fn level_of(cls: &str) -> Option<usize> {
    match cls {
        "subsection-head" => Some(0),
        "paragraph-head" => Some(1),
        "subparagraph-head" => Some(2),
        "clause-head" => Some(3),
        "subclause-head" => Some(4),
        _ => None,
    }
}

fn designator() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^\[?\(([A-Za-z0-9]+)\)\s*")
}

fn is_lower(d: &str) -> bool {
    d.chars().any(|c| c.is_alphabetic()) && !d.chars().any(|c| c.is_uppercase())
}

fn is_upper(d: &str) -> bool {
    d.chars().any(|c| c.is_alphabetic()) && !d.chars().any(|c| c.is_lowercase())
}

fn roman(d: &str) -> bool {
    !d.is_empty() && (d.chars().all(|c| "ivx".contains(c)) || d.chars().all(|c| "IVX".contains(c)))
}

/// How deep a designator sits: (a) 0, (1) 1, (A) 2, (i) 3, (I) 4, (aa) 5. `printed` is its
/// indentation.
pub fn depth(d: &str, printed: usize, held: usize) -> usize {
    if !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()) {
        return 1;
    }
    let c: Vec<char> = d.chars().collect();
    if c.len() == 2 && c[0] == c[1] && is_lower(d) && printed >= 4 {
        return 5;
    }
    if roman(d) {
        if is_lower(d) {
            return if printed >= 2 || (printed >= 1 && held >= 3) { 3 } else { 0 };
        }
        return if printed >= 3 { 4 } else { 2 };
    }
    if is_upper(d) { 2 } else { 0 }
}

fn entity(name: &str) -> Option<String> {
    if let Some(n) = name.strip_prefix('#') {
        let code = match n.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => n.parse().ok()?,
        };
        return Some(char::from_u32(code).unwrap_or('\u{FFFD}').to_string());
    }
    let c = match name {
        "quot" => '"', "amp" => '&', "lt" => '<', "gt" => '>', "apos" => '\'', "nbsp" => '\u{a0}',
        "ndash" => '–', "mdash" => '—', "sect" => '§', "para" => '¶', "lsquo" => '‘', "rsquo" => '’',
        "ldquo" => '“', "rdquo" => '”', "hellip" => '…', "frac12" => '½', "frac14" => '¼', "frac34" => '¾',
        "deg" => '°', "times" => '×', "minus" => '−', "bull" => '•', "middot" => '·', "copy" => '©',
        "reg" => '®', "dagger" => '†', "Dagger" => '‡', "prime" => '′', "Prime" => '″', "thinsp" => '\u{2009}',
        "ensp" => '\u{2002}', "emsp" => '\u{2003}', "shy" => '\u{ad}', "eacute" => 'é', "Eacute" => 'É',
        "aacute" => 'á', "iacute" => 'í', "oacute" => 'ó', "uacute" => 'ú', "ntilde" => 'ñ', "uuml" => 'ü',
        "percnt" => '%', "dollar" => '$', "cent" => '¢', "pound" => '£', "plusmn" => '±', "le" => '≤', "ge" => '≥',
        _ => return None,
    };
    Some(c.to_string())
}

/// Character references made the characters they stand for.
pub fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '#')).map(|j| j + 1).unwrap_or(rest.len());
        let name = &rest[1..end];
        match entity(name) {
            Some(text) if !name.is_empty() => {
                out.push_str(&text);
                rest = &rest[end..];
                if rest.starts_with(';') {
                    rest = &rest[1..];
                }
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn clean(s: &str) -> String {
    static SUP: OnceLock<Regex> = OnceLock::new();
    static TAG: OnceLock<Regex> = OnceLock::new();
    static SPACE: OnceLock<Regex> = OnceLock::new();
    let s = re(&SUP, r"(?s)<sup>.*?</sup>").replace_all(s, "");
    let s = re(&TAG, r"<[^>]+>").replace_all(&s, "");
    let s = unescape(&s);
    bracton::text::strip(&re(&SPACE, r"\s+").replace_all(&s, " ")).to_string()
}

/// {number: {"title", "page", "paras"}} for every section in one of govinfo's pages.
pub fn sections(text: &str) -> BTreeMap<String, Json> {
    static HEAD: OnceLock<Regex> = OnceLock::new();
    static BODY: OnceLock<Regex> = OnceLock::new();
    static NUMBER: OnceLock<Regex> = OnceLock::new();
    let mut out = BTreeMap::new();
    let mut starts: Vec<usize> = text.match_indices("<!-- documentid:").map(|(i, _)| i).collect();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    starts.push(text.len());
    for w in starts.windows(2) {
        let part = &text[w[0]..w[1]];
        let m = re(&HEAD, r#"(?s)documentPDFPage:(\d+) -->\s*<!-- itempath:[^>]*/Sec\. [^>]*-->.*?<h3 class="section-head">(.*?)</h3>"#)
            .captures(part);
        let body = re(&BODY, r"(?s)<!-- field-start:statute -->(.*?)<!-- field-end:statute -->").captures(part);
        let (Some(m), Some(body)) = (m, body) else { continue };
        let cleaned = clean(&m[2]);
        let Some(head) = re(&NUMBER, r"^§+\s*([0-9A-Za-z-]+)\.\s*(.*)").captures(&cleaned) else { continue };
        out.insert(head[1].to_string(), json!({"title": &head[2], "page": m[1].parse::<i64>().unwrap(),
                                                "paras": paragraphs(&body[1])}));
    }
    out
}

pub fn paragraphs(body: &str) -> Vec<Json> {
    static PARA: OnceLock<Regex> = OnceLock::new();
    static EM: OnceLock<Regex> = OnceLock::new();
    let mut path: Vec<String> = vec![];
    let mut out = vec![];
    for c in re(&PARA, r#"(?s)<(p|h4) class="([^"]+)">(.*?)</(?:p|h4)>"#).captures_iter(body) {
        let (cls, inner) = (&c[2], &c[3]);
        let text = clean(inner);
        if text.is_empty() || cls == "footnote" {
            continue;
        }
        let head = level_of(cls).is_some();
        let em = re(&EM, r"(\d)em").captures(cls);
        let mut level = match level_of(cls) {
            Some(l) => l,
            None => em.map(|e| e[1].parse().unwrap()).unwrap_or(0),
        };
        let indent = level;
        let block = cls.contains("block") || cls.contains("flush");
        let mut rest: &str = &text;
        while !block {
            let Some(m) = designator().captures(rest) else { break };
            let d = m[1].to_string();
            if !head {
                level = depth(&d, level, path.len());
            }
            path.truncate(level.min(path.len()));
            path.push(d);
            rest = &rest[m.get(0).unwrap().end()..];
            if head || !designator().is_match(rest) {
                break;
            }
            level += 1;
        }
        let cite: Vec<&String> = if block && level < path.len() { path[..level + 1].iter().collect() } else { path.iter().collect() };
        out.push(json!({"c": cite.iter().map(|p| format!("({})", p)).collect::<String>(), "i": indent,
                        "h": head as i64, "t": text}));
    }
    out
}
