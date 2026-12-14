//! The text of sections of the Revised Code of Washington (RCW), read directly from the
//! certified official PDFs, as paragraphs with their cites.
//!
//! Each section is {"title", "page", "paras"}, where each paragraph is
//! {"c": "(1)(a)(i)", "i": depth, "h": 0, "t": text} — the same shape `usc` produces.

use crate::usc::unescape;
use regex::Regex;
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Horizontal indent (in PDF points) of a new paragraph or section heading in RCW PDFs.
/// Body left margin is ~51.84pt; indented paragraphs start at ~87.84pt.
const INDENT_X: f64 = 72.0;

fn designator() -> &'static Regex {
    re!(r"^\[?\(([A-Za-z0-9]+)\)\s*")
}

fn is_lower(d: &str) -> bool {
    !d.is_empty() && d.chars().all(|c| c.is_ascii_lowercase())
}

fn is_upper(d: &str) -> bool {
    !d.is_empty() && d.chars().all(|c| c.is_ascii_uppercase())
}

fn is_roman_lower(d: &str) -> bool {
    !d.is_empty() && d.chars().all(|c| matches!(c, 'i' | 'v' | 'x' | 'l'))
}

fn is_roman_upper(d: &str) -> bool {
    !d.is_empty() && d.chars().all(|c| matches!(c, 'I' | 'V' | 'X' | 'L'))
}

/// RCW hierarchy: (1) -> (a) -> (i) -> (A) -> (I).
/// Disambiguates single-letter roman numerals `(i)`, `(v)`, `(x)` and `(I)`, `(V)`, `(X)`
/// using the current path stack and whether the preceding paragraph introduced a list (`:`).
pub fn depth(d: &str, path: &[(usize, String)], prev_colon: bool, inline_step: usize) -> usize {
    if !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()) {
        return 0;
    }
    let at = |lvl: usize| path.iter().rev().find(|(l, _)| *l == lvl).map(|(_, s)| s.as_str());
    let max_lvl = path.last().map(|(l, _)| *l);
    if is_lower(d) {
        if is_roman_lower(d) {
            if d.len() > 1 {
                return 2;
            }
            if d == "i" {
                let in_alpha = max_lvl.is_some_and(|l| l >= 1);
                if in_alpha && (inline_step > 0 || prev_colon || at(1) != Some("h")) {
                    return 2;
                }
                return 1;
            }
            if d == "v" && at(2) == Some("iv") {
                return 2;
            }
            if d == "x" && at(2) == Some("ix") {
                return 2;
            }
        }
        return 1;
    }
    if is_upper(d) {
        if is_roman_upper(d) {
            if d.len() > 1 {
                return 4;
            }
            if d == "I" {
                let in_upper = max_lvl.is_some_and(|l| l >= 3);
                if in_upper && (inline_step > 0 || prev_colon || at(3) != Some("H")) {
                    return 4;
                }
                return 3;
            }
            if d == "V" && at(4) == Some("IV") {
                return 4;
            }
            if d == "X" && at(4) == Some("IX") {
                return 4;
            }
        }
        return 3;
    }
    0
}

/// Split an RCW section's opening paragraph (after `RCW <num> `) into `(caption, body)`.
/// Captions end at the first period (or `."`) followed by whitespace (or end of string),
/// e.g. `Tax imposed—Rates. (1) Beginning...` or `"Assessment year," "fiscal year." The ...`.
fn split_caption(rest: &str) -> (String, String) {
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'.' {
            // Skip closing quote if the caption ends in `."`
            let mut end = i + 1;
            if end < bytes.len() && matches!(bytes[end], b'"' | b'\'') {
                end += 1;
            } else if rest[end..].starts_with('”') {
                end += '”'.len_utf8();
            }
            // Don't split on abbreviations like "U.S." or "No." or "Sec." inside a caption.
            let before = &rest[..i];
            let abbrev = before.ends_with("U.S")
                || before.ends_with("No")
                || before.ends_with("Sec")
                || before.ends_with("St")
                || before.ends_with("Rev")
                || before.ends_with("Dept")
                || before.ends_with("c");
            if !abbrev && (end == bytes.len() || rest[end..].starts_with(char::is_whitespace)) {
                let mut body = rest[end..].trim();
                // Keep parenthetical effective/expiration notes (e.g. "(Effective until January 1, 2030.)")
                // as part of the caption so an inline `(1)` immediately after starts subsection (1).
                while body.starts_with("(Effective")
                    || body.starts_with("(Expires")
                    || body.starts_with("(Contingent")
                {
                    if let Some(close) = body.find(')') {
                        let next_end = rest.len() - body.len() + close + 1;
                        end = next_end;
                        body = rest[end..].trim();
                    } else {
                        break;
                    }
                }
                return (rest[..end].trim().to_string(), body.to_string());
            }
        }
        i += rest[i..].chars().next().map_or(1, char::len_utf8);
    }
    (rest.trim().to_string(), String::new())
}

/// True when a paragraph ends with the RCW legislative history bracket (e.g. `[2026 c 238 s 201.]`),
/// which marks the end of the statutory text and the start of notes.
fn has_history_bracket(text: &str) -> bool {
    re!(r"\[\s*(?:\d{4}\s+[^\]]*c\s+\d+|Prior:|Code\s+\d{4}|RRS\s+)[^\]]*\]\s*$").is_match(text)
}

/// Strip the trailing legislative history bracket `[2026 c 238 s 201.]` from a statutory paragraph
/// so the paragraph text matches the statutory words without tripping over notes, while keeping
/// the main text intact for `Printed::placed`.
fn strip_history_bracket(text: &str) -> &str {
    if let Some(m) = re!(r"\s*\[\s*(?:\d{4}\s+[^\]]*c\s+\d+|Prior:|Code\s+\d{4}|RRS\s+)[^\]]*\]\s*$").find(text) {
        text[..m.start()].trim_end()
    } else {
        text
    }
}

/// Parse a sequence of visual lines `(page, x0, text)` into RCW sections.
pub fn sections_from_lines(lines: &[(usize, f64, String)]) -> BTreeMap<String, Json> {
    let sec_re = re!(r"^RCW\s+(\d+[A-Z]?\.\d+[A-Z]?\.\d+[A-Z]?)\s+(.*)$");
    let chap_re = re!(r"^(?:Chapter\s+\d+[A-Z]?\.\d+[A-Z]?\s+RCW|Title\s+\d+[A-Z]?\s+RCW)$");

    // Collect raw (section_number, start_page, title, raw_paragraphs)
    let mut out: BTreeMap<String, Json> = BTreeMap::new();
    let mut cur_sec: Option<(String, usize, String, Vec<String>, bool)> = None;

    let flush = |out: &mut BTreeMap<String, Json>, cur: &mut Option<(String, usize, String, Vec<String>, bool)>| {
        if let Some((num, page, title, raw_paras, _)) = cur.take() {
            let paras = build_paragraphs(&raw_paras);
            out.entry(num).or_insert_with(|| json!({"title": title, "page": page, "paras": paras}));
        }
    };

    for (page, x0, text) in lines {
        let t = text.trim();
        if t.is_empty() {
            continue;
        }
        if chap_re.is_match(t) {
            flush(&mut out, &mut cur_sec);
            continue;
        }
        if *x0 >= INDENT_X {
            if let Some(cap) = sec_re.captures(t) {
                flush(&mut out, &mut cur_sec);
                let num = cap[1].to_string();
                let rest = cap[2].to_string();
                cur_sec = Some((num, *page, rest, vec![], false));
                continue;
            }
        }
        let Some((_, _, ref mut head_buf, ref mut paras, ref mut in_notes)) = cur_sec else {
            continue;
        };
        if *in_notes {
            continue;
        }
        if paras.is_empty() {
            // Still accumulating paragraph 0 (the section caption + any inline opening text)
            if *x0 >= INDENT_X {
                // First indented paragraph after the section heading/caption line
                let (title, first_body) = split_caption(head_buf);
                *head_buf = title;
                if !first_body.is_empty() {
                    let ended = has_history_bracket(&first_body);
                    let cleaned = strip_history_bracket(&first_body).to_string();
                    if !cleaned.is_empty() {
                        paras.push(cleaned);
                    }
                    if ended {
                        *in_notes = true;
                        continue;
                    }
                }
                let ended = has_history_bracket(t);
                let cleaned = strip_history_bracket(t).to_string();
                if !cleaned.is_empty() {
                    paras.push(cleaned);
                }
                if ended {
                    *in_notes = true;
                }
            } else {
                // Continuation of the heading/opening paragraph
                head_buf.push(' ');
                head_buf.push_str(t);
                if has_history_bracket(head_buf) {
                    let (title, first_body) = split_caption(head_buf);
                    *head_buf = title;
                    let cleaned = strip_history_bracket(&first_body).to_string();
                    if !cleaned.is_empty() {
                        paras.push(cleaned);
                    }
                    *in_notes = true;
                }
            }
        } else if *x0 >= INDENT_X {
            // New paragraph (or a centered/indented table cell on its own line)
            let ended = has_history_bracket(t);
            let cleaned = strip_history_bracket(t).to_string();
            if !cleaned.is_empty() {
                paras.push(cleaned);
            }
            if ended {
                *in_notes = true;
            }
        } else {
            // Continuation line of the current paragraph
            let last = paras.last_mut().unwrap();
            last.push(' ');
            last.push_str(t);
            if has_history_bracket(last) {
                let trimmed = strip_history_bracket(last).to_string();
                *last = trimmed;
                *in_notes = true;
            }
        }
    }
    // If a section ended without hitting notes or another indented paragraph, split its caption now.
    if let Some((_, _, ref mut head_buf, ref mut paras, _)) = cur_sec {
        if paras.is_empty() {
            let (title, first_body) = split_caption(head_buf);
            *head_buf = title;
            let cleaned = strip_history_bracket(&first_body).to_string();
            if !cleaned.is_empty() {
                paras.push(cleaned);
            }
        }
    }
    flush(&mut out, &mut cur_sec);
    out
}

/// Convert raw statutory paragraphs of an RCW section into `[{"c", "i", "h", "t"}]`.
pub fn build_paragraphs(raw: &[String]) -> Vec<Json> {
    let mut path: Vec<(usize, String)> = vec![];
    let mut prev_colon = false;
    let mut out = vec![];
    for text in raw {
        let t = text.trim();
        if t.is_empty() {
            continue;
        }
        let mut rest = t;
        let mut step = 0usize;
        let mut last_depth = path.last().map(|(l, _)| *l).unwrap_or(0);
        while let Some(m) = designator().captures(rest) {
            let d = m[1].to_string();
            let lvl = depth(&d, &path, prev_colon, step);
            while path.last().is_some_and(|(l, _)| *l >= lvl) {
                path.pop();
            }
            path.push((lvl, d));
            last_depth = lvl;
            rest = &rest[m.get(0).unwrap().end()..];
            step += 1;
            if !designator().is_match(rest) {
                break;
            }
        }
        let cite: String = path.iter().map(|(_, p)| format!("({})", p)).collect();
        out.push(json!({"c": cite, "i": last_depth, "h": 0, "t": t}));
        prev_colon = t.trim_end().ends_with(':');
    }
    out
}

/// Extract RCW sections from pages `first..=last` (1-based) of `pdf`, ignoring words with `y0 >= foot`.
pub fn sections(pdf: &Path, first: usize, last: usize, foot: f64) -> BTreeMap<String, Json> {
    let out = Command::new("pdftotext")
        .args(["-bbox", "-f", &first.to_string(), "-l", &last.to_string()])
        .arg(pdf)
        .arg("-")
        .output()
        .unwrap_or_else(|e| crate::fail(format!("pdftotext: {}", e)));
    if !out.status.success() {
        crate::fail(format!("pdftotext: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let xml = String::from_utf8_lossy(&out.stdout);
    let lines = lines_from_bbox_xml(&xml, first, foot);
    sections_from_lines(&lines)
}

/// Group pdftotext `-bbox` XML words into lines per page, sorted top-to-bottom by yMin
/// (grouping within 2.5pt) and left-to-right by xMin, independent of PDF stream order.
fn lines_from_bbox_xml(xml: &str, first: usize, foot: f64) -> Vec<(usize, f64, String)> {
    let word = re!(r#"<page |<word xMin="[\d.]+" yMin="[\d.]+" xMax="[\d.]+" yMax="[\d.]+">.*?</word>"#);
    let mut lines: Vec<(usize, f64, String)> = vec![];
    let mut cur_page: usize = 0;
    let mut page_words: Vec<(f64, f64, String)> = vec![];
    let flush_page = |lines: &mut Vec<(usize, f64, String)>, page: usize, words: &mut Vec<(f64, f64, String)>| {
        if words.is_empty() {
            return;
        }
        words.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        let mut line_y = words[0].0;
        let mut cur: Vec<(f64, String)> = vec![];
        let flush_line = |lines: &mut Vec<(usize, f64, String)>, cur: &mut Vec<(f64, String)>| {
            if cur.is_empty() {
                return;
            }
            cur.sort_by(|a, b| a.0.total_cmp(&b.0));
            let x0 = cur[0].0;
            let text = cur.iter().map(|(_, w)| w.as_str()).collect::<Vec<_>>().join(" ");
            lines.push((page, x0, text));
            cur.clear();
        };
        for (y0, x0, w) in words.drain(..) {
            if !cur.is_empty() && (y0 - line_y).abs() >= 2.5 {
                flush_line(lines, &mut cur);
            }
            if cur.is_empty() {
                line_y = y0;
            }
            cur.push((x0, w));
        }
        flush_line(lines, &mut cur);
    };
    let mut page = first - 1;
    for m in word.find_iter(xml).map(|m| m.as_str()) {
        if m == "<page " {
            flush_page(&mut lines, cur_page, &mut page_words);
            page += 1;
            cur_page = page;
            continue;
        }
        let parts: Vec<&str> = m.splitn(9, '"').collect();
        let x0: f64 = parts[1].parse().unwrap();
        let y0: f64 = parts[3].parse().unwrap();
        if y0 >= foot {
            continue;
        }
        let raw_w = &parts[8][1..parts[8].len() - "</word>".len()];
        let w = if raw_w.contains('&') { unescape(raw_w) } else { raw_w.to_string() };
        page_words.push((y0, x0, w));
    }
    flush_page(&mut lines, cur_page, &mut page_words);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rcw_hierarchy_and_roman_disambiguation() {
        let raw = vec![
            "(1)(a) First item:".to_string(),
            "(i) Sub one;".to_string(),
            "(ii) Sub two;".to_string(),
            "(b) Second item:".to_string(),
            "(i)(A) Upper A:".to_string(),
            "(I) Roman one;".to_string(),
            "(II) Roman two.".to_string(),
            "(2) Second subsection.".to_string(),
        ];
        let paras = build_paragraphs(&raw);
        let cites: Vec<&str> = paras.iter().map(|p| p["c"].as_str().unwrap()).collect();
        assert_eq!(cites, vec![
            "(1)(a)", "(1)(a)(i)", "(1)(a)(ii)", "(1)(b)",
            "(1)(b)(i)(A)", "(1)(b)(i)(A)(I)", "(1)(b)(i)(A)(II)", "(2)"
        ]);
    }

    #[test]
    fn rcw_letter_i_after_h() {
        let raw = vec![
            "(1) List:".to_string(),
            "(g) item g;".to_string(),
            "(h) item h;".to_string(),
            "(i) item i;".to_string(),
            "(j) item j.".to_string(),
        ];
        let paras = build_paragraphs(&raw);
        let cites: Vec<&str> = paras.iter().map(|p| p["c"].as_str().unwrap()).collect();
        assert_eq!(cites, vec!["(1)", "(1)(g)", "(1)(h)", "(1)(i)", "(1)(j)"]);
    }

    #[test]
    fn rcw_sections_and_notes_cutoff() {
        let lines = vec![
            (4, 87.84, "RCW 82A.04.030 Tax imposed—Rates. (1) Beginning January 1,".to_string()),
            (4, 51.84, "2028, a tax is imposed at a rate of 9.9 percent.".to_string()),
            (4, 87.84, "(2) If taxable income is less than zero, no tax is due. [2026 c 238 s 201.]".to_string()),
            (4, 87.84, "Findings—Intent—2026 c 238: \"(1) The legislature finds...".to_string()),
            (4, 87.84, "(2) These general fund dollars...".to_string()),
            (6, 87.84, "RCW 82A.04.360 Taxable income—Standard deduction. In computing".to_string()),
            (6, 51.84, "taxable income, a deduction of $1,000,000 is allowed. [2026 c 238 s 314.]".to_string()),
        ];
        let secs = sections_from_lines(&lines);
        assert!(secs.contains_key("82A.04.030"));
        let s30 = &secs["82A.04.030"];
        assert_eq!(s30["page"], 4);
        assert_eq!(s30["title"], "Tax imposed—Rates.");
        let cites: Vec<&str> = s30["paras"].as_array().unwrap().iter().map(|p| p["c"].as_str().unwrap()).collect();
        assert_eq!(cites, vec!["(1)", "(2)"]);
        // Single-paragraph section without subsections gets cite ""
        let s360 = &secs["82A.04.360"];
        assert_eq!(s360["page"], 6);
        let c360: Vec<&str> = s360["paras"].as_array().unwrap().iter().map(|p| p["c"].as_str().unwrap()).collect();
        assert_eq!(c360, vec![""]);
    }

    #[test]
    fn rcw_effective_date_parenthetical_in_caption() {
        let lines = vec![
            (2, 87.84, "RCW 82.45.010 \"Sale\" defined. (Effective until January 1, 2030.)".to_string()),
            (2, 51.84, "(1) As used in this chapter, \"sale\" has its ordinary meaning.".to_string()),
            (2, 87.84, "(2)(a) The term also includes controlling interests. [2025 c 159 s 1.]".to_string()),
        ];
        let secs = sections_from_lines(&lines);
        let s010 = &secs["82.45.010"];
        assert_eq!(s010["title"], "\"Sale\" defined. (Effective until January 1, 2030.)");
        let cites: Vec<&str> = s010["paras"].as_array().unwrap().iter().map(|p| p["c"].as_str().unwrap()).collect();
        assert_eq!(cites, vec!["(1)", "(2)(a)"]);
    }

    #[test]
    fn rcw_out_of_order_pdf_stream_words() {
        // Reproduces RCW 82.25.901 where the PDF stream emits the second line before the first.
        let xml = r#"<page width="612" height="792">
<word xMin="51.84" yMin="319.14" xMax="90.0" yMax="329.0">October</word>
<word xMin="93.0" yMin="319.14" xMax="102.0" yMax="329.0">1,</word>
<word xMin="105.0" yMin="319.14" xMax="130.0" yMax="329.0">2019.</word>
<word xMin="135.0" yMin="319.14" xMax="210.0" yMax="329.0">[2019 c 445 s 409.]</word>
<word xMin="87.84" yMin="307.14" xMax="110.0" yMax="317.0">RCW</word>
<word xMin="114.0" yMin="307.14" xMax="155.0" yMax="317.0">82.25.901</word>
<word xMin="160.0" yMin="307.14" xMax="240.0" yMax="317.0">Effective date—2019 c 445.</word>
<word xMin="245.0" yMin="307.14" xMax="265.0" yMax="317.0">This</word>
<word xMin="268.0" yMin="307.14" xMax="285.0" yMax="317.0">act</word>
<word xMin="288.0" yMin="307.14" xMax="312.0" yMax="317.0">takes</word>
<word xMin="315.0" yMin="307.14" xMax="345.0" yMax="317.0">effect</word>
</page>"#;
        let lines = lines_from_bbox_xml(xml, 1, 740.0);
        let secs = sections_from_lines(&lines);
        let s = &secs["82.25.901"];
        assert_eq!(s["paras"][0]["t"], "This act takes effect October 1, 2019.");
    }
}
