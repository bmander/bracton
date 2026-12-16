//! The text of sections of the King County Code (KCC), read directly from the official Title PDFs
//! published by the Clerk of the King County Council, as paragraphs with their cites.
//!
//! Each section is {"title", "page", "paras"}, where each paragraph is
//! {"c": "(A)(1)(a)", "i": depth, "h": 0, "t": text} — the same parenthesized shape `usc` and
//! `rcw` produce so `bracton::cite::under` and `site-build` work uniformly across editions.

use crate::usc::unescape;
use regex::Regex;
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// Horizontal indent (in PDF points) of a new paragraph, subsection, or section heading in KCC
/// PDFs. Body continuation lines start at 72.0pt; indented lines start at ~96pt–115pt.
const INDENT_X: f64 = 85.0;

/// Match a leading KCC subdivision designator and return `(level, key, byte_end)`:
///   A.   -> level 0 ("A")
///   1.   -> level 1 ("1")
///   a.   -> level 2 ("a")
///   (1)  -> level 3 ("1")
///   (a)  -> level 4 ("a")
fn match_designator(s: &str) -> Option<(usize, String, usize)> {
    let upper = re!(r"^([A-Z])\.\s+");
    if let Some(m) = upper.captures(s) {
        return Some((0, m[1].to_string(), m.get(0).unwrap().end()));
    }
    let digit = re!(r"^(\d+)\.\s+");
    if let Some(m) = digit.captures(s) {
        return Some((1, m[1].to_string(), m.get(0).unwrap().end()));
    }
    let lower = re!(r"^([a-z])\.\s+");
    if let Some(m) = lower.captures(s) {
        return Some((2, m[1].to_string(), m.get(0).unwrap().end()));
    }
    let pdigit = re!(r"^\((\d+)\)\s+");
    if let Some(m) = pdigit.captures(s) {
        return Some((3, m[1].to_string(), m.get(0).unwrap().end()));
    }
    let plower = re!(r"^\(([a-z])\)\s+");
    if let Some(m) = plower.captures(s) {
        return Some((4, m[1].to_string(), m.get(0).unwrap().end()));
    }
    None
}

/// Split a KCC section's opening paragraph (after `<num> `) into `(caption, body)`.
/// Captions end at the first non-abbreviation period (or `."`) followed by whitespace or end of
/// string, e.g. `Tax imposed - payment, collection and remittal. There is hereby...`.
fn split_caption(rest: &str) -> (String, String) {
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'.' {
            let mut end = i + 1;
            if end < bytes.len() && matches!(bytes[end], b'"' | b'\'') {
                end += 1;
            } else if rest[end..].starts_with('”') {
                end += '”'.len_utf8();
            }
            let before = &rest[..i];
            let abbrev = before.ends_with("U.S")
                || before.ends_with("U.S.C")
                || before.ends_with("K.C.C")
                || before.ends_with("K.C")
                || before.ends_with("No")
                || before.ends_with("Sec")
                || before.ends_with("Ord")
                || before.ends_with("Res")
                || before.ends_with("St")
                || before.ends_with("Rev")
                || before.ends_with("Dept")
                || before.ends_with("c");
            if !abbrev && (end == bytes.len() || rest[end..].starts_with(char::is_whitespace)) {
                let mut body = rest[end..].trim();
                while body.starts_with("(Effective")
                    || body.starts_with("(Expires")
                    || body.starts_with("(expires")
                    || body.starts_with("(Contingent")
                {
                    if let Some(close) = body.find(')') {
                        end = rest.len() - body.len() + close + 1;
                        if rest[end..].starts_with('.') {
                            end += 1;
                        }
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

fn history_re() -> &'static Regex {
    re!(r"\s*\(\s*(?:Ord\.|Res\.|Metro\s+Res\.)\s*\d+[^)]*\)\.?\s*$")
}

/// True when a paragraph ends with the KCC ordinance history parenthetical, e.g.
/// `(Ord. 17291 § 3, 2012: Ord. 384 §§ 1-2, 7, 1970. Formerly K.C.C. 4.28.010).`
fn has_history_paren(text: &str) -> bool {
    history_re().is_match(text)
}

/// Strip the trailing ordinance history parenthetical from a statutory paragraph.
fn strip_history_paren(text: &str) -> &str {
    if let Some(m) = history_re().find(text) {
        text[..m.start()].trim_end()
    } else {
        text
    }
}

fn is_revisers_note(t: &str) -> bool {
    let trimmed = t.trim_start_matches('*');
    trimmed.starts_with("Reviser's note:") || trimmed.starts_with("Reviser’s note:")
}

/// Parse a sequence of visual lines `(page, x0, text)` into KCC sections.
pub fn sections_from_lines(lines: &[(usize, f64, String)]) -> BTreeMap<String, Json> {
    let sec_re = re!(r"^(\d+[A-Z]?\.\d+[A-Z]?\.\d+[A-Z]?)(?:\s+(.*))?$");
    let chap_re = re!(r"^0?\d+[A-Z]?\.\d+[A-Z]?\s+[A-Z][A-Z\s\-–—,()]+$");
    let title_re = re!(r"^Title\s+\d+[A-Z]?$");

    let mut out: BTreeMap<String, Json> = BTreeMap::new();
    let mut cur_sec: Option<(String, usize, String, Vec<String>, bool)> = None;
    let mut in_toc = false;
    let mut toc_seen: BTreeSet<String> = BTreeSet::new();

    let flush = |out: &mut BTreeMap<String, Json>, cur: &mut Option<(String, usize, String, Vec<String>, bool)>| {
        if let Some((num, page, mut head_buf, mut raw_paras, _)) = cur.take() {
            if raw_paras.is_empty() && !head_buf.is_empty() {
                let (title, first_body) = split_caption(&head_buf);
                head_buf = title;
                let cleaned = strip_history_paren(&first_body).to_string();
                if !cleaned.is_empty() {
                    raw_paras.push(cleaned);
                }
            }
            let paras = build_paragraphs(&raw_paras);
            out.entry(num).or_insert_with(|| json!({"title": head_buf, "page": page, "paras": paras}));
        }
    };

    for (page, x0, text) in lines {
        let t = text.trim();
        if t.is_empty() {
            continue;
        }
        if t == "Sections:" || t == "Section:" || t.starts_with("Sections: ") {
            flush(&mut out, &mut cur_sec);
            in_toc = true;
            toc_seen.clear();
            continue;
        }
        if title_re.is_match(t) || (*x0 >= INDENT_X && !in_toc && chap_re.is_match(t)) {
            flush(&mut out, &mut cur_sec);
            continue;
        }
        if in_toc {
            if *x0 >= INDENT_X {
                if let Some(cap) = sec_re.captures(t) {
                    let num = cap[1].to_string();
                    if toc_seen.contains(&num) {
                        // First section number repeated after TOC: start of chapter body.
                        in_toc = false;
                        let rest = cap.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
                        cur_sec = Some((num, *page, rest, vec![], false));
                        continue;
                    }
                    toc_seen.insert(num);
                }
            }
            continue;
        }
        if *x0 >= INDENT_X {
            if let Some(cap) = sec_re.captures(t) {
                flush(&mut out, &mut cur_sec);
                let num = cap[1].to_string();
                let rest = cap.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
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
        if is_revisers_note(t) {
            *in_notes = true;
            continue;
        }
        if paras.is_empty() {
            if *x0 >= INDENT_X {
                let (title, first_body) = split_caption(head_buf);
                *head_buf = title;
                if !first_body.is_empty() {
                    let ended = has_history_paren(&first_body);
                    let cleaned = strip_history_paren(&first_body).to_string();
                    if !cleaned.is_empty() {
                        paras.push(cleaned);
                    }
                    if ended {
                        *in_notes = true;
                        continue;
                    }
                }
                let ended = has_history_paren(t);
                let cleaned = strip_history_paren(t).to_string();
                if !cleaned.is_empty() {
                    paras.push(cleaned);
                }
                if ended {
                    *in_notes = true;
                }
            } else {
                if !head_buf.is_empty() {
                    head_buf.push(' ');
                }
                head_buf.push_str(t);
                if has_history_paren(head_buf) {
                    let (title, first_body) = split_caption(head_buf);
                    *head_buf = title;
                    let cleaned = strip_history_paren(&first_body).to_string();
                    if !cleaned.is_empty() {
                        paras.push(cleaned);
                    }
                    *in_notes = true;
                }
            }
        } else if *x0 >= INDENT_X {
            let ended = has_history_paren(t);
            let cleaned = strip_history_paren(t).to_string();
            if !cleaned.is_empty() {
                paras.push(cleaned);
            }
            if ended {
                *in_notes = true;
            }
        } else {
            let last = paras.last_mut().unwrap();
            last.push(' ');
            last.push_str(t);
            if has_history_paren(last) {
                let trimmed = strip_history_paren(last).to_string();
                *last = trimmed;
                *in_notes = true;
            }
        }
    }
    flush(&mut out, &mut cur_sec);
    out
}

/// Convert raw statutory paragraphs of a KCC section into `[{"c", "i", "h", "t"}]`.
pub fn build_paragraphs(raw: &[String]) -> Vec<Json> {
    let mut path: Vec<(usize, String)> = vec![];
    let mut out = vec![];
    for text in raw {
        let t = text.trim();
        if t.is_empty() {
            continue;
        }
        let mut rest = t;
        let mut last_depth = path.last().map(|(l, _)| *l).unwrap_or(0);
        while let Some((lvl, key, end)) = match_designator(rest) {
            while path.last().is_some_and(|(l, _)| *l >= lvl) {
                path.pop();
            }
            path.push((lvl, key));
            last_depth = lvl;
            rest = &rest[end..];
            if match_designator(rest).is_none() {
                break;
            }
        }
        let cite: String = path.iter().map(|(_, p)| format!("({})", p)).collect();
        out.push(json!({"c": cite, "i": last_depth, "h": 0, "t": t}));
    }
    out
}

/// Extract KCC sections from pages `first..=last` (1-based) of `pdf`, keeping words with
/// `y0 >= head` and `y0 < foot`.
pub fn sections(pdf: &Path, first: usize, last: usize, head: f64, foot: f64) -> BTreeMap<String, Json> {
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
    let lines = lines_from_bbox_xml(&xml, first, head, foot);
    sections_from_lines(&lines)
}

/// Group pdftotext `-bbox` XML words into lines per page, sorted top-to-bottom by yMin
/// (grouping within 2.5pt) and left-to-right by xMin, independent of PDF stream order.
fn lines_from_bbox_xml(xml: &str, first: usize, head: f64, foot: f64) -> Vec<(usize, f64, String)> {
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
        let y1: f64 = parts[7].parse().unwrap();
        if y1 <= head || y0 >= foot {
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
    fn kcc_hierarchy() {
        let raw = vec![
            "A. First subsection:".to_string(),
            "1. Item one:".to_string(),
            "a. Sub a;".to_string(),
            "b. Sub b;".to_string(),
            "2. Item two.".to_string(),
            "B. Second subsection.".to_string(),
        ];
        let paras = build_paragraphs(&raw);
        let cites: Vec<&str> = paras.iter().map(|p| p["c"].as_str().unwrap()).collect();
        assert_eq!(cites, vec!["(A)", "(A)(1)", "(A)(1)(a)", "(A)(1)(b)", "(A)(2)", "(B)"]);
    }

    #[test]
    fn kcc_toc_skipped_and_revisers_notes_cut_off() {
        let lines = vec![
            (68, 199.7, "4A.500 SALES AND USE TAXES".to_string()),
            (68, 72.0, "Sections:".to_string()),
            (68, 108.0, "4A.500.010 Sales or use tax.".to_string()),
            (68, 108.0, "4A.500.040 Sales and use tax - stadium and exhibition center.".to_string()),
            (68, 108.0, "4A.500.010 Sales or use tax.".to_string()),
            (68, 108.0, "A. There is hereby levied a sales or use tax.".to_string()),
            (68, 108.0, "B. The rate of the tax shall be one-half of one percent. (Ord. 17291 § 3, 2012).".to_string()),
            (68, 108.0, "*Reviser's note: Expires January 1, 2035.".to_string()),
            (69, 108.0, "4A.500.040 Sales and use tax - stadium and exhibition center. There is hereby".to_string()),
            (69, 72.0, "imposed a tax equal to 0.016 percent. (Ord. 12807 § 2, 1997).".to_string()),
        ];
        let secs = sections_from_lines(&lines);
        assert!(secs.contains_key("4A.500.010"));
        assert!(secs.contains_key("4A.500.040"));
        let s10 = &secs["4A.500.010"];
        assert_eq!(s10["page"], 68);
        assert_eq!(s10["title"], "Sales or use tax.");
        let cites: Vec<&str> = s10["paras"].as_array().unwrap().iter().map(|p| p["c"].as_str().unwrap()).collect();
        assert_eq!(cites, vec!["(A)", "(B)"]);
        assert_eq!(s10["paras"][1]["t"], "B. The rate of the tax shall be one-half of one percent.");
        let s40 = &secs["4A.500.040"];
        assert_eq!(s40["page"], 69);
        assert_eq!(s40["title"], "Sales and use tax - stadium and exhibition center.");
        assert_eq!(s40["paras"][0]["c"], "");
        assert_eq!(s40["paras"][0]["t"], "There is hereby imposed a tax equal to 0.016 percent.");
    }
}
