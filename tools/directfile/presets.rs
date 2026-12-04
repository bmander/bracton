//! The tax form's presets: each of Direct File's scenarios, as cases/title26/directfile has it, as the
//! answers the form on the site would be given, and the answer no to all it asks besides.
//!
//!     cargo run --release -p tools --bin directfile_presets > site/presets.json
//!
//! A case's events and assumptions are its answers, the filer named `you` (a couple on a joint return
//! is one taxpayer, as in section 1, and the spouses keep their names). What the form does not ask
//! about, as the earned income credit's facts, is left out. Then the form is run as the page runs it:
//! each question still asked is answered no (none, or no more), until none is left. A scenario is kept
//! only where the tax the form then works out is the one Direct File works out, as the case expects it.

use bracton::{form, lang};
use regex::Regex;
use serde_json::{json, Value as Json};
use std::cmp::Ordering;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering as Atomic};
use std::sync::{Arc, Mutex};

const YEAR: i64 = 2024;
const LINE: &str = r"^(event|assume) (\w+)\((.*?)\)(?: = (.+?))?(?: on \S+ attested by \S+(?: via .*)?| because .*)?$";
const TAX: &str = r"(?m)^expect tax_imposed\(\w+, 2024\) = (-?\$[\d,.]+)( within \$0\.50)?$";

fn status_name(status: &str) -> &'static str {
    match status {
        "single" => "single",
        "marriedFilingJointly" => "married filing jointly",
        "marriedFilingSeparately" => "married filing separately",
        "headOfHousehold" => "head of household",
        "qualifiedSurvivingSpouse" => "surviving spouse",
        other => panic!("KeyError: {:?}", other),
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the repository").to_path_buf()
}

/// An amount as an exact decimal: the digits, with their sign, and the exponent.
fn amount(text: &str) -> (i128, i32) {
    let s = text.replace(['$', ','], "");
    let bad = || -> ! { panic!("decimal.InvalidOperation: {:?}", s) };
    let t = s.trim();
    let (negative, t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let (mantissa, exp) = match t.find(['e', 'E']) {
        Some(i) => (&t[..i], t[i + 1..].parse::<i32>().unwrap_or_else(|_| bad())),
        None => (t, 0),
    };
    let (whole, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty() && frac.is_empty() || !whole.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit()) {
        bad();
    }
    let digits: i128 = format!("{}{}", whole, frac).parse().unwrap_or_else(|_| bad());
    (if negative { -digits } else { digits }, exp - frac.len() as i32)
}

/// Two amounts at the one exponent, the lesser of theirs.
fn aligned(a: (i128, i32), b: (i128, i32)) -> (i128, i128) {
    let e = a.1.min(b.1);
    let at = |(n, x): (i128, i32)| 10i128.checked_pow((x - e) as u32).and_then(|by| n.checked_mul(by)).expect("too large");
    (at(a), at(b))
}

/// The lines of a text, split at any line boundary.
fn splitlines(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            out.push(&text[start..i]);
            start = i + c.len_utf8();
            if c == '\r' && matches!(chars.peek(), Some((_, '\n'))) {
                chars.next();
                start += 1;
            }
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// The case's events and assumptions, as the page sends answers.
fn answers(root: &Path, line_re: &Regex, text: &str) -> Vec<Json> {
    let who = if text.contains("event joint_return(couple") { "couple" } else { "primary" };
    let path = root.join("form.brac");
    let open = indexmap::IndexMap::from([(path.clone(), form::ledger(YEAR, &[]))]);
    let program = lang::load(&path, Some(&open)).unwrap_or_else(|e| panic!("{}", e));
    let mut out = vec![];
    for line in splitlines(text) {
        let Some(m) = line_re.captures(line) else { continue };
        let (kind, pred, args) = (&m[1], &m[2], &m[3]);
        let value = m.get(4).map(|v| v.as_str());
        if !program.facts.contains_key(pred) && !program.terms.get(pred).map(|d| d.stub).unwrap_or(false) {
            continue;                               // not what the form asks about
        }
        let args: Vec<&str> = args.split(", ").map(|a| if a == who { "you" } else { a }).collect();
        out.push(json!({"pred": pred, "args": args, "value": value, "stub": kind == "assume",
                        "shown": format!("{}({})", pred, args.join(", "))}));
    }
    out
}

/// What a value is, in a message: a string as it is, null as None, yes and no as True and False.
fn text_of(v: Option<&Json>) -> String {
    match v {
        None | Some(Json::Null) => "None".into(),
        Some(Json::String(s)) => s.clone(),
        Some(Json::Bool(b)) => if *b { "True".into() } else { "False".into() },
        Some(other) => other.to_string(),
    }
}

fn truthy(v: Option<&Json>) -> bool {
    match v {
        None | Some(Json::Null) => false,
        Some(Json::Bool(b)) => *b,
        Some(Json::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Some(Json::String(s)) => !s.is_empty(),
        Some(Json::Array(a)) => !a.is_empty(),
        Some(Json::Object(o)) => !o.is_empty(),
    }
}

fn preset(root: &Path, line_re: &Regex, tax_re: &Regex, path: &Path) -> Option<Json> {
    let stem = path.file_stem().unwrap().to_string_lossy();
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
    let expected = tax_re.captures(&text)?;
    let (facts, mut denied) = (answers(root, line_re, &text), vec![]);
    let mut r = Json::Null;
    let mut done = false;
    for _ in 0..60 {
        let request = json!({"year": YEAR, "facts": facts, "denied": denied}).to_string();
        let answer = form::ask(root, &request).unwrap_or_else(|e| panic!("{}: {}", stem, e));
        r = serde_json::from_str(&answer).expect("the form's answer");
        if truthy(r.get("problem")) {
            eprintln!("{}: {}", stem, text_of(r.get("problem")));
            return None;
        }
        let questions = r["questions"].as_array().expect("questions");
        if questions.is_empty() {
            done = true;
            break;
        }
        for q in questions {
            let pattern: Vec<Json> = q["args"].as_array().expect("args").iter().map(|a| a["value"].clone()).collect();
            denied.push(json!({"pred": q["pred"], "pattern": pattern, "shown": q["key"], "said": q["none"]}));
        }
    }
    if !done {
        eprintln!("{}: still asking", stem);
        return None;
    }
    let want = amount(&expected[1]);
    let close = expected.get(2).is_some();
    let got = if truthy(r.get("decided")) { Some(amount(r["amount"].as_str().expect("the amount"))) } else { None };
    let differs = match got {
        None => true,
        Some(got) => {
            let (g, w) = aligned(got, want);
            if close {
                let (off, half) = aligned(((g - w).abs(), want.1.min(got.1)), (50, -2));
                off.cmp(&half) == Ordering::Greater
            } else {
                g != w
            }
        }
    };
    if differs {
        eprintln!("{}: the form works out {}, Direct File {}", stem, text_of(r.get("amount")), &expected[1]);
        return None;
    }
    let status = Regex::new(r"(?m)^# filing status: (\w+)").unwrap().captures(&text).expect("a filing status")[1].to_string();
    Some(json!({"name": stem, "status": status_name(&status), "tax": &expected[1],
                "facts": facts, "denied": denied}))
}

/// JSON written compactly, with no spaces after separators, and anything but
/// printable ASCII escaped.
fn dump(v: &Json, out: &mut String) {
    match v {
        Json::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                dump(x, out);
            }
            out.push(']');
        }
        Json::Object(o) => {
            out.push('{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                string(k, out);
                out.push(':');
                dump(x, out);
            }
            out.push('}');
        }
        Json::String(s) => string(s, out),
        other => out.push_str(&other.to_string()),
    }
}

fn string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            ' '..='~' => out.push(c),
            _ => {
                let mut units = [0u16; 2];
                for u in c.encode_utf16(&mut units) {
                    write!(out, "\\u{:04x}", u).unwrap();
                }
            }
        }
    }
    out.push('"');
}

fn main() {
    let root = Arc::new(root());
    let mut paths: Vec<PathBuf> = std::fs::read_dir(root.join("cases").join("title26").join("directfile"))
        .expect("cases/title26/directfile")
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().map(|n| n.to_string_lossy().ends_with(".brac")).unwrap_or(false))
        .collect();
    paths.sort_by_key(|p| p.file_stem().unwrap().to_string_lossy().to_lowercase());
    let paths = Arc::new(paths);
    let results: Arc<Mutex<Vec<Option<Json>>>> = Arc::new(Mutex::new(vec![None; paths.len()]));
    let next = Arc::new(AtomicUsize::new(0));
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let threads: Vec<_> = (0..workers).map(|_| {
        let (root, paths, results, next) = (root.clone(), paths.clone(), results.clone(), next.clone());
        std::thread::Builder::new()
            .stack_size(256 << 20)                  // the interpreter recurses deeply
            .spawn(move || {
                let (line_re, tax_re) = (Regex::new(LINE).unwrap(), Regex::new(TAX).unwrap());
                loop {
                    let i = next.fetch_add(1, Atomic::SeqCst);
                    if i >= paths.len() {
                        break;
                    }
                    let p = preset(&root, &line_re, &tax_re, &paths[i]);
                    results.lock().unwrap()[i] = p;
                }
            })
            .expect("a thread")
    }).collect();
    for t in threads {
        if t.join().is_err() {
            std::process::exit(1);
        }
    }
    let presets: Vec<Json> = results.lock().unwrap().drain(..).flatten().collect();
    eprintln!("{} of {} scenarios kept", presets.len(), paths.len());
    let mut out = String::new();
    dump(&Json::Array(presets), &mut out);
    print!("{}", out);
}
