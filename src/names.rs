//! Names in any script, and the warnings that keep them honest.
//!
//! A name is a Unicode identifier: a letter or `_`, then letters, marks, digits or `_`. Case
//! means nothing. Names are compared after NFKC normalisation.
//!
//! A name here is a party, a kind or a rule's variable, and a name that looks like another is a
//! way to deceive an audit. So the program warns of a name that mixes scripts and of two names
//! that look alike (Unicode Technical Standard #39), and refuses outright the characters that
//! make text display in an order other than the order it is read.

use crate::text::category;
use crate::where_::{Said, Where};
use indexmap::IndexMap;
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

/// Characters that reorder how text is displayed: refused anywhere in a file.
pub fn is_reordering(c: char) -> bool {
    matches!(c as u32, 0x202A..=0x202E | 0x2066..=0x2069)
}

pub fn starts_name(c: char) -> bool {
    let cat = category(c);
    c == '_' || cat.starts_with('L') || cat == "Nl"
}

pub fn continues_name(c: char) -> bool {
    let cat = category(c);
    c == '_' || cat.starts_with('L') || cat.starts_with('M') || matches!(cat, "Nd" | "Nl" | "Pc")
}

/// The end (a byte index) of the name that starts at byte i.
pub fn scan_name(text: &str, i: usize) -> usize {
    let mut chars = text[i..].char_indices();
    let mut end = match chars.next() {
        Some((_, c)) => i + c.len_utf8(),
        None => return i + 1,
    };
    for (j, c) in chars {
        if !continues_name(c) {
            break;
        }
        end = i + j + c.len_utf8();
    }
    end
}

pub fn normal(name: &str) -> String {
    name.nfkc().collect()
}

pub fn describe(c: char) -> String {
    let name = unicode_names2::name(c).map(|n| n.to_string()).unwrap_or_else(|| "unnamed".to_string());
    format!("U+{:04X} {}", c as u32, name)
}

// ---------------------------------------------------------------- scripts

fn scripts_table() -> &'static Vec<(u32, u32, &'static str)> {
    static TABLE: OnceLock<Vec<(u32, u32, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("unicode/scripts.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| {
                let mut parts = l.split_whitespace();
                let lo = u32::from_str_radix(parts.next().unwrap(), 16).unwrap();
                let hi = u32::from_str_radix(parts.next().unwrap(), 16).unwrap();
                (lo, hi, parts.next().unwrap())
            })
            .collect()
    })
}

pub fn script(c: char) -> &'static str {
    let table = scripts_table();
    let n = c as u32;
    let i = table.partition_point(|(lo, _, _)| *lo <= n);
    if i > 0 {
        let (lo, hi, s) = table[i - 1];
        if lo <= n && n <= hi {
            return s;
        }
    }
    "Unknown"
}

/// Scripts written together (UTS #39, 5.1): Japanese, Korean and Chinese with Bopomofo.
fn augmented(s: &str) -> Option<&'static [&'static str]> {
    match s {
        "Han" => Some(&["Han", "Japanese", "Korean", "Han_with_Bopomofo"]),
        "Hiragana" | "Katakana" => Some(&["Japanese"]),
        "Hangul" => Some(&["Korean"]),
        "Bopomofo" => Some(&["Han_with_Bopomofo"]),
        _ => None,
    }
}

pub fn scripts_of(name: &str) -> BTreeSet<&'static str> {
    name.chars().map(script).filter(|s| *s != "Common" && *s != "Inherited").collect()
}

/// More than one script, beyond Latin with the scripts of Chinese, Japanese or Korean (UTS #39's
/// "highly restrictive").
pub fn mixes_scripts(name: &str) -> bool {
    let mut found = scripts_of(name);
    if found.iter().filter(|s| **s != "Latin").all(|s| augmented(s).is_some()) {
        found.remove("Latin");
    }
    let sets: Vec<BTreeSet<&str>> = found
        .iter()
        .map(|s| match augmented(s) {
            Some(xs) => xs.iter().copied().collect(),
            None => [*s].into_iter().collect(),
        })
        .collect();
    if sets.is_empty() {
        return false;
    }
    let mut common = sets[0].clone();
    for s in &sets[1..] {
        common = common.intersection(s).copied().collect();
    }
    common.is_empty()
}

// ---------------------------------------------------------------- looking alike

fn prototypes() -> &'static HashMap<char, String> {
    static TABLE: OnceLock<HashMap<char, String>> = OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("unicode/confusables.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut parts = l.split_whitespace();
                let source = char::from_u32(u32::from_str_radix(parts.next()?, 16).ok()?)?;
                let target: String = parts.next()?.split('.')
                    .filter_map(|x| char::from_u32(u32::from_str_radix(x, 16).ok()?))
                    .collect();
                Some((source, target))
            })
            .collect()
    })
}

pub fn skeleton(name: &str) -> String {
    let table = prototypes();
    let mapped: String = name.nfd().map(|c| table.get(&c).cloned().unwrap_or_else(|| c.to_string())).collect();
    mapped.nfd().collect()
}

/// Warnings for {name: where it is first written}.
pub fn deceptive(names: &IndexMap<String, Where>) -> Vec<Said> {
    let mut out = vec![];
    for (name, place) in names {
        if mixes_scripts(name) {
            let scripts: Vec<&str> = scripts_of(name).into_iter().collect();
            out.push(Said::new(place, format!("{} mixes scripts ({}), so it may not be what it looks like",
                name, scripts.join(", "))));
        }
    }
    let mut groups: IndexMap<String, Vec<&String>> = IndexMap::new();
    for name in names.keys() {
        groups.entry(skeleton(name)).or_default().push(name);
    }
    for group in groups.values() {
        if group.len() > 1 && !group.iter().all(|n| n.is_ascii()) {
            let mut sorted = group.clone();
            sorted.sort_by(|a, b| (!a.is_ascii(), a).cmp(&(!b.is_ascii(), b)));
            let first = sorted[0];
            for other in &sorted[1..] {
                let odd: Vec<String> = other.chars().filter(|c| !first.contains(*c)).map(describe).collect();
                out.push(Said::new(&names[*other], format!("{} looks like {} ({}) but is another name: {}",
                    other, first, names[first], odd.join(", "))));
            }
        }
    }
    out
}
