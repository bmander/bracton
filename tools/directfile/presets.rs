//! The site's example ledgers: each of Direct File's scenarios, as cases/title26/directfile has it, as
//! the answers a ledger toward the tax on the site is given.
//!
//!     cargo run --release -p tools --bin directfile_presets > site/presets.json
//!
//! A case's events and assumptions are its answers, the filer named `you` (a couple on a joint return
//! is one taxpayer, as in section 1, and the spouses keep their names). What the tax does not ask
//! about, as the earned income credit's facts, is left out. Then it is worked out as the page works it
//! out: what the tax still asks that it needs is answered no (none, or no more), until nothing it needs
//! is left; what it could do without is left open, and so blank. A scenario is kept only where the tax
//! then worked out is the one Direct File works out, as the case expects it.

use bracton::json::{text_of, truthy};
use bracton::text::splitlines;
use bracton::{form, lang};
use regex::Regex;
use serde_json::{json, Value as Json};
use std::cmp::Ordering;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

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
    let (negative, digits, exp) = form::decimal(&s).unwrap_or_else(|| bad());
    let digits: i128 = digits.parse().unwrap_or_else(|_| bad());
    let exp = i32::try_from(exp).unwrap_or_else(|_| bad());
    (if negative { -digits } else { digits }, exp)
}

/// Two amounts at the one exponent, the lesser of theirs.
fn aligned(a: (i128, i32), b: (i128, i32)) -> (i128, i128) {
    let e = a.1.min(b.1);
    let at = |(n, x): (i128, i32)| 10i128.checked_pow((x - e) as u32).and_then(|by| n.checked_mul(by)).expect("too large");
    (at(a), at(b))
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
        // what may be left blank is; what the tax needs is answered no
        let needed: Vec<&Json> = r["questions"].as_array().expect("questions").iter()
            .filter(|q| q["required"] == json!(true)).collect();
        if needed.is_empty() {
            done = true;
            break;
        }
        for q in needed {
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
    let root = root();
    let mut paths: Vec<PathBuf> = std::fs::read_dir(root.join("cases").join("title26").join("directfile"))
        .expect("cases/title26/directfile")
        .map(|e| e.unwrap().path())
        .filter(|p| p.file_name().map(|n| n.to_string_lossy().ends_with(".brac")).unwrap_or(false))
        .collect();
    paths.sort_by_key(|p| p.file_stem().unwrap().to_string_lossy().to_lowercase());
    let (line_re, tax_re) = (Regex::new(LINE).unwrap(), Regex::new(TAX).unwrap());
    let found = std::panic::catch_unwind(|| bracton::threads::parallel(&paths, |p| preset(&root, &line_re, &tax_re, p)))
        .unwrap_or_else(|_| std::process::exit(1));
    let presets: Vec<Json> = found.into_iter().flatten().collect();
    eprintln!("{} of {} scenarios kept", presets.len(), paths.len());
    let mut out = String::new();
    dump(&Json::Array(presets), &mut out);
    print!("{}", out);
}
