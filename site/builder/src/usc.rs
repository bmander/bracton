//! The text of sections of the United States Code, from govinfo's pages, as paragraphs with their
//! cites.
//!
//! A paragraph is {"c": "(a)(2)(B)", "i": indentation, "h": 1 for a heading, "t": text}.

use regex::Regex;
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;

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
    re!(r"^\[?\(([A-Za-z0-9]+)\)\s*")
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
    let s = re!(r"(?s)<sup>.*?</sup>").replace_all(s, "");
    let s = re!(r"<[^>]+>").replace_all(&s, "");
    let s = unescape(&s);
    bracton::text::strip(&re!(r"\s+").replace_all(&s, " ")).to_string()
}

/// {number: {"title", "page", "paras"}} for every section in one of govinfo's pages.
pub fn sections(text: &str) -> BTreeMap<String, Json> {
    let mut out = BTreeMap::new();
    let mut starts: Vec<usize> = text.match_indices("<!-- documentid:").map(|(i, _)| i).collect();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    starts.push(text.len());
    for w in starts.windows(2) {
        let part = &text[w[0]..w[1]];
        let m = re!(r#"(?s)documentPDFPage:(\d+) -->\s*<!-- itempath:[^>]*/Sec\. [^>]*-->.*?<h3 class="section-head">(.*?)</h3>"#)
            .captures(part);
        let body = re!(r"(?s)<!-- field-start:statute -->(.*?)<!-- field-end:statute -->").captures(part);
        let (Some(m), Some(body)) = (m, body) else { continue };
        let cleaned = clean(&m[2]);
        let Some(head) = re!(r"^§+\s*([0-9A-Za-z-]+)\.\s*(.*)").captures(&cleaned) else { continue };
        out.insert(head[1].to_string(), json!({"title": &head[2], "page": m[1].parse::<i64>().unwrap(),
                                                "paras": paragraphs(&body[1]), "notes": notes(part)}));
    }
    out
}

/// The notes printed under a section, each with its heading, the public laws it names, and its
/// text, a paragraph to a line.
pub fn notes(part: &str) -> Vec<Json> {
    let heads: Vec<(usize, usize, String)> = re!(r#"(?s)<h4 class="(?:[a-z]+-)?note-head">(.*?)</h4>"#).captures_iter(part)
        .map(|c| { let m = c.get(0).unwrap(); (m.start(), m.end(), clean(&c[1])) }).collect();
    let mut out = vec![];
    for (i, (_, end, head)) in heads.iter().enumerate() {
        let until = heads.get(i + 1).map(|h| h.0).unwrap_or(part.len());
        let body: Vec<String> = re!(r#"(?s)<p class="[^"]*">(.*?)</p>"#).captures_iter(&part[*end..until])
            .map(|c| clean(&c[1])).filter(|t| !t.is_empty()).collect();
        if body.is_empty() {
            continue; // a heading over the notes that follow, as "Editorial Notes"
        }
        let text = body.join("\n");
        let mut laws: Vec<String> = vec![];
        for m in re!(r"Pub\. L\. (\d+)[–-](\d+)").captures_iter(&text) {
            let law = format!("{}-{}", &m[1], &m[2]);
            if !laws.contains(&law) {
                laws.push(law);
            }
        }
        out.push(json!({"h": head, "pl": laws, "t": text}));
    }
    out
}

pub fn paragraphs(body: &str) -> Vec<Json> {
    let mut path: Vec<(usize, String)> = vec![];
    let mut out = vec![];
    for c in re!(r#"(?s)<(p|h4) class="([^"]+)">(.*?)</(?:p|h4)>"#).captures_iter(body) {
        let (cls, inner) = (&c[2], &c[3]);
        let text = clean(inner);
        if text.is_empty() || cls == "footnote" {
            continue;
        }
        let head = level_of(cls).is_some();
        let em = re!(r"(\d)em").captures(cls);
        let mut level = match level_of(cls) {
            Some(l) => l,
            None => em.map(|e| e[1].parse().unwrap()).unwrap_or(0),
        };
        let indent = level;
        let block = cls.contains("block") || cls.contains("flush");
        // the designators it opens with, but for a block or flush paragraph, which has none
        let mut rest: &str = if block { "" } else { &text };
        while let Some(m) = designator().captures(rest) {
            let d = m[1].to_string();
            if !head {
                level = depth(&d, level, path.len());
            }
            while path.last().is_some_and(|(l, _)| *l >= level) {
                path.pop();
            }
            path.push((level, d));
            rest = &rest[m.get(0).unwrap().end()..];
            if head || !designator().is_match(rest) {
                break;
            }
            level += 1;
        }
        let cite: Vec<&str> = if block {
            path.iter().take_while(|(l, _)| *l <= level).map(|(_, p)| p.as_str()).collect()
        } else {
            path.iter().map(|(_, p)| p.as_str()).collect()
        };
        out.push(json!({"c": cite.iter().map(|p| format!("({})", p)).collect::<String>(), "i": indent,
                        "h": head as i64, "t": text}));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_without_subsections() {
        let html = r#"
            <p class="statutory-body">In the case of a minister of the gospel, gross income does not include&mdash;</p>
            <p class="statutory-body-1em">(1) the rental value of a home furnished to him as part of his compensation; or</p>
            <p class="statutory-body-1em">(2) the rental allowance paid to him as part of his compensation.</p>
        "#;
        let paras = paragraphs(html);
        let cites: Vec<&str> = paras.iter().map(|p| p["c"].as_str().unwrap()).collect();
        assert_eq!(cites, vec!["", "(1)", "(2)"]);
    }

    #[test]
    fn nested_paragraphs_and_flush_blocks() {
        let html = r#"
            <h4 class="subsection-head">(a) In general</h4>
            <p class="statutory-body">Intro:</p>
            <p class="statutory-body-1em">(1) first</p>
            <p class="statutory-body-2em">(A) alpha</p>
            <p class="statutory-body-block-1em">flush under (1)</p>
            <p class="statutory-body-1em">(2) second</p>
            <p class="statutory-body-flush0_hang1">flush under (a)</p>
        "#;
        let paras = paragraphs(html);
        let cites: Vec<&str> = paras.iter().map(|p| p["c"].as_str().unwrap()).collect();
        assert_eq!(cites, vec!["(a)", "(a)", "(a)(1)", "(a)(1)(A)", "(a)(1)", "(a)(2)", "(a)"]);
    }
}
