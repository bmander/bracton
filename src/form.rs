//! The interview beside the title on the site: the tax section 1 imposes, asked for from the top
//! of the rules down.
//!
//! The page sends the year and every answer so far; this says what is still to be asked, from
//! `interview`, or, when nothing is, the tax and how it follows. Each question is a fact the rules
//! still need, with what is known of it filled in and the rest left to the answer: a name for an
//! argument the rules have not settled, a choice, a value, or yes, or no (none). It is worded as
//! the declaration's `asks` has it, where it says, with its gloss as the rules have it beside.
//! Where every one counts, as of the items a sum is taken of, it is asked again, with what is
//! answered so far, until the answer is that there are no more.
//!
//! Runs wherever the interpreter does: in the browser, compiled to WebAssembly, from the files the
//! site's build packs (rules/title26, what was published that they rest on, and bracton.toml), or
//! here, for the tests.
//!
//! The goal is the tax, `tax_imposed(you, YEAR)`, unless the request names another: any term the
//! rules conclude, from anywhere in them, with each argument given or left open (null) for the
//! answer to name. Each question says the chain of rules it was come to by, from the goal down, so
//! that the page can draw the way from the goal to it. The answers are facts about the person, not
//! about the goal: one asked on the way to one goal counts on the way to any other.
//!
//! ```text
//! ask(root, r#"{"year": 2018, "facts": [], "denied": []}"#)
//! ask(root, r#"{"year": 2024, "goal": {"pred": "earned_income", "args": ["you", "2024"]}, "facts": [], "denied": []}"#)
//! ```

use crate::engine::{Env, Ground, Model, Step, Suppose, IN};
use indexmap::IndexMap;
use crate::interview::{none_wording, wording, Interview, Question};
use crate::lang::{self, Decl, Expr, Program};
use crate::names;
use crate::proof::{render_with_rules, Named, Of};
use crate::types::Type;
use crate::values::{show, Tri, Value};
use crate::where_::Where;
use crate::json::truthy;
use crate::{fs, text};
use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::Signed;
use regex::Regex;
use serde_json::{json, Map, Value as Json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub const GOAL: &str = "tax_imposed";
pub const WHO: &str = "you";

fn kind(typ: Option<&Type>) -> String {
    match typ {
        None => "name".into(),
        Some(t) if matches!(&*t.kind, "party" | "symbol") => "name".into(),
        Some(t) if &*t.kind == "one_of" => "choice".into(),
        Some(t) => t.kind.to_string(),
    }
}

/// What to enter, in words: as the declaration notes it, or as its type is.
fn describe(typ: Option<&Type>) -> String {
    match typ {
        Some(t) if !t.note.is_empty() => t.note.clone(),
        None => "a name you choose for it, to tell it apart".into(),
        Some(t) => match &*t.kind {
            "symbol" => "a name you choose for it, to tell it apart".into(),
            "party" => "a name".into(),
            "one_of" => String::new(), // the list says: choose one
            _ => t.describe(),
        },
    }
}

/// What was typed, as a name: lower case, and each run of anything else, spaces and punctuation,
/// written as _. Acme Corp. is acme_corp.
pub fn to_name(text: &str) -> Result<String, String> {
    let lowered = names::normal(text).to_lowercase();
    let mut words: Vec<String> = vec![];
    let mut current = String::new();
    for c in lowered.chars() {
        if c.is_alphanumeric() {
            current.push(c);
        } else if !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    let name = words.join("_");
    let first = name.chars().next();
    if name.is_empty() || !names::starts_name(first.unwrap()) || names::scan_name(&name, 0) != name.len() {
        return Err(format!("a name starts with a letter, as acme does, not {}", text::repr(text)));
    }
    if lang::reserved(&name) {
        return Err(format!("{} is a word the rules use; choose another name", name));
    }
    Ok(name)
}

/// A number as a decimal literal writes it: its sign, its digits, and the power of ten they are
/// multiplied by. None if it is not one.
pub fn decimal(text: &str) -> Option<(bool, String, i64)> {
    let t = text::strip(text).replace('_', "");
    let (negative, t) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, &t[..]),
    };
    let (mantissa, exponent) = match t.find(['e', 'E']) {
        Some(i) => (&t[..i], t[i + 1..].parse::<i64>().ok()?),
        None => (t, 0),
    };
    let (whole, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    if !whole.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((negative, format!("{}{}", whole, frac), exponent - frac.len() as i64))
}

/// `f"${n:,.2f}"` of a Decimal: rounded half to even.
fn dollars(negative: bool, digits: &str, exponent: i64) -> String {
    let n: BigInt = digits.parse().unwrap_or_default();
    // the amount in cents, rounded half to even
    let shift = exponent + 2;
    let cents = if shift >= 0 {
        n * BigInt::from(10).pow(shift as u32)
    } else {
        let d = BigInt::from(10).pow((-shift) as u32);
        let (q, r) = n.div_rem(&d);
        let twice = &r * 2;
        if twice > d || (twice == d && q.is_odd()) { q + 1 } else { q }
    };
    let text = format!("{:03}", cents.abs());
    let (whole, part) = text.split_at(text.len() - 2);
    format!("${}{}.{}", if negative { "-" } else { "" }, text::grouped(whole), part)
}

/// `f"{n.normalize():f}"` of a Decimal.
fn plain_number(negative: bool, digits: &str, exponent: i64) -> String {
    let mut digits = digits.trim_start_matches('0').to_string();
    let mut exponent = exponent;
    if digits.is_empty() {
        return format!("{}0", if negative { "-" } else { "" });
    }
    while digits.ends_with('0') {
        digits.pop();
        exponent += 1;
    }
    let body = if exponent >= 0 {
        format!("{}{}", digits, "0".repeat(exponent as usize))
    } else {
        let places = (-exponent) as usize;
        if digits.len() > places {
            format!("{}.{}", &digits[..digits.len() - places], &digits[digits.len() - places..])
        } else {
            format!("0.{}{}", "0".repeat(places - digits.len()), digits)
        }
    };
    format!("{}{}", if negative { "-" } else { "" }, body)
}

/// What was typed, as the ledger writes a value of that type; an error if it is not one.
pub fn read(text: &str, typ: Option<&Type>) -> Result<String, String> {
    let text = text::strip(text);
    if text.is_empty() {
        return Err("nothing was entered".into());
    }
    match kind(typ).as_str() {
        "name" => to_name(text),
        "choice" => {
            let name = text.strip_prefix(':').unwrap_or(text);
            if !typ.unwrap().choices.iter().any(|c| &**c == name) {
                return Err(format!("not one of the choices: {}", text));
            }
            Ok(name.to_string())
        }
        "amount" | "unit" => match decimal(&text.replace([',', '$'], "")) {
            Some((neg, digits, exp)) => Ok(dollars(neg, &digits, exp)),
            None => Err(format!("not an amount: {}", text)),
        },
        "number" => match decimal(&text.replace(',', "")) {
            Some((neg, digits, exp)) => Ok(plain_number(neg, &digits, exp)),
            None => Err(format!("not a number: {}", text)),
        },
        "date" | "period" => match value(text) {
            Ok(v) if typ.unwrap().admits(&v) => Ok(text.to_string()),
            _ => Err(format!("not {}: {}", typ.unwrap().describe(), text)),
        },
        _ => Ok(text.to_string()),
    }
}

/// A month by its name, as a Month written as a number reads it: January, jan or Jan. is 1.
fn month_number(text: &str) -> Option<&'static str> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    const NUMBERS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"];
    let word = text::strip(text).trim_end_matches('.').to_lowercase();
    if word.len() < 3 || !word.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let full = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    (0..12).find(|&i| word.starts_with(MONTHS[i]) && full[i].starts_with(&word)).map(|i| NUMBERS[i])
}

/// An argument of the goal as typed: as its type reads it, where the declaration gives one; else
/// as a value is written in the rules (2024, 2024-12-31, "text"), or, failing that or where it is a
/// name, as an answer writes a name: Brandon as brandon, so that what is said of it is said of the goal.
fn goal_arg(text: &str, typ: Option<&Type>) -> Result<Value, String> {
    if typ.is_some() {
        return value(&read(text, typ)?);
    }
    match value(text::strip(text)) {
        Ok(Value::Sym(_)) | Err(_) => value(&to_name(text)?),
        Ok(v) => Ok(v),
    }
}

/// A value written as the ledger writes it.
fn value(text: &str) -> Result<Value, String> {
    let place = Where::words("form");
    let mut t = lang::Tokens::new(text, &place, true).map_err(|e| e.to_string())?;
    let e = lang::parse_expr(&mut t).map_err(|e| e.to_string())?;
    lang::ground_term(&e, &place).map_err(|e| e.to_string())
}

fn get_str<'a>(v: &'a Json, key: &str) -> &'a str {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("")
}

fn args_of(f: &Json) -> Vec<String> {
    f.get("args").and_then(|a| a.as_array())
        .map(|a| a.iter().map(|x| x.as_str().map(|s| s.to_string()).unwrap_or_else(|| x.to_string())).collect())
        .unwrap_or_default()
}

fn text_of(v: &Json) -> String {
    match v {
        Json::Null => String::new(),
        Json::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn ledger(year: i64, facts: &[Json]) -> String {
    ledger_using(year, facts, None)
}

/// The form's ledger, using as well the file of rules a goal is declared in, where it is not
/// section 1's: `rules.title26.sec32`, as `use` names it.
pub fn ledger_using(year: i64, facts: &[Json], also: Option<&str>) -> String {
    let uses: Vec<String> = also.map(|u| u.to_string()).into_iter().collect();
    ledger_with(year, facts, &uses)
}

/// The form's ledger, using as well each file named, as `use` names it, other than section 1's.
pub fn ledger_with(year: i64, facts: &[Json], uses: &[String]) -> String {
    ledger_for(year, facts, &["rules.title26.sec1".to_string()], uses)
}

/// The form's ledger for an edition's entry modules and any additional modules used.
pub fn ledger_for(year: i64, facts: &[Json], entries: &[String], uses: &[String]) -> String {
    let on = format!("{}-04-15", year + 1);
    let mut lines = String::new();
    for f in facts {
        let mut atom = format!("{}({})", get_str(f, "pred"), args_of(f).join(", "));
        if truthy(f.get("value")) {
            atom += &format!(" = {}", text_of(&f["value"]));
        }
        if truthy(f.get("stub")) {
            // law not encoded: what the person said, assumed
            lines += &format!("assume {} because \"the interview was told so\"\n", atom);
        } else {
            lines += &format!("event {} on {} attested by {}\n", atom, on, get_str(f, "by"));
        }
    }
    let mut all_uses: Vec<&str> = vec![];
    for u in entries.iter().chain(uses.iter()) {
        if !u.is_empty() && !all_uses.contains(&u.as_str()) {
            all_uses.push(u.as_str());
        }
    }
    let use_lines: String = all_uses.into_iter().map(|u| format!("use {}\n", u)).collect();
    format!("ledger form \"what the interview was told\"\n\n{}\n{}", use_lines, lines)
}

/// What the form works out: a name the rules conclude or declare, with each argument known or left
/// for the answers to name.
pub struct Goal {
    pub pred: String,
    pub args: Vec<Option<String>>, // as typed, or None where open
}

impl Goal {
    /// The tax, for the year.
    pub fn tax(year: i64) -> Goal {
        Goal { pred: GOAL.into(), args: vec![Some(WHO.into()), Some(year.to_string())] }
    }

    fn of(req: &Json, year: i64) -> Result<Goal, String> {
        let Some(g) = req.get("goal").filter(|g| !g.is_null()) else { return Ok(Goal::tax(year)) };
        let pred = get_str(g, "pred");
        if pred.is_empty() || names::scan_name(pred, 0) != pred.len() {
            return Err(format!("not a name: {}", text::repr(pred)));
        }
        let args = g.get("args").and_then(|a| a.as_array()).into_iter().flatten()
            .map(|a| Some(text_of(a)).filter(|t| !text::strip(t).is_empty())).collect();
        Ok(Goal { pred: pred.into(), args })
    }
}

/// The file of rules that declares a name, as `use` names it: the first in rules/title26 with a
/// `term`, `fact` or `judgment` of it, or a rule or table that concludes it.
pub fn declaring(root: &Path, pred: &str) -> Option<String> {
    declaring_in(root, pred, &["rules/title26".to_string()])
}

/// Like `declaring`, searching each directory (relative to `root`) in order.
pub fn declaring_in(root: &Path, pred: &str, dirs: &[String]) -> Option<String> {
    let name = regex::escape(pred);
    let declares = Regex::new(&format!(r"(?m)^(?:public\s+)?(?:term|fact|judgment|stub)\s+{}\s*\(", name)).unwrap();
    let concludes = Regex::new(&format!(r"(?m)^\s+{}\s*\(", name)).unwrap();
    let mut texts: Vec<(String, String)> = vec![];
    for dir in dirs {
        let prefix = dir.trim_matches('/').replace('/', ".");
        let files: Vec<PathBuf> = fs::files_in(&root.join(dir)).into_iter()
            .filter(|f| f.extension().map(|e| e == "brac").unwrap_or(false)).collect();
        for f in files {
            let Some(stem) = f.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
            let module = if prefix.is_empty() { stem } else { format!("{}.{}", prefix, stem) };
            texts.push((module, fs::read_to_string(&f).unwrap_or_default()));
        }
    }
    let found = texts.iter().find(|(_, t)| declares.is_match(t))
        .or_else(|| texts.iter().find(|(_, t)| concludes.is_match(t)))?;
    Some(found.0.clone())
}

fn csv_rows(path: &Path) -> Vec<BTreeMap<String, String>> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let rows = lang::read_csv(&text);
    let Some((head, _)) = rows.first() else { return vec![] };
    rows[1..].iter().filter(|(r, _)| !r.is_empty())
        .map(|(r, _)| head.iter().cloned().zip(r.iter().cloned()).collect()).collect()
}

/// What the Secretary and the Bureau of Labor Statistics published that the year's tax rests on,
/// as ledgers in cases/title26 record it: the uses and the events to add to the form's ledger,
/// which the page does not show. The price indexes are only those the year's adjustments read, so
/// the interpreter is not set to work out every other year's: the CPI, all of it (it is short);
/// and of the chained CPI, the twelve months ending with each August a base year or the year
/// before ends on, as they stood when the August before the year was first published (section
/// 1(f)(6)(A)). The Tax Table, for a year one is on record for.
pub fn published(root: &Path, year: i64) -> (String, String) {
    let place = root.join("cases").join("title26");
    let uses = if fs::exists(&place.join("tax_tables").join(format!("{}.csv", year))) {
        "use cases.title26.tax_tables\n".to_string()
    } else {
        String::new()
    };
    let indexes = place.join("price_indexes");
    if !fs::exists(&indexes.join("cpi-u.csv")) {
        return (uses, String::new());
    }
    let col = |r: &BTreeMap<String, String>, k: &str| r.get(k).cloned().unwrap_or_default();
    let mut events: Vec<String> = csv_rows(&indexes.join("cpi-u.csv")).iter().map(|r| format!(
        "event consumer_price_index({}) = {} on 2016-12-31 attested by department_of_labor\n", col(r, "Month"), col(r, "Index")))
        .collect();
    let rows = csv_rows(&indexes.join("c-cpi-u.csv"));
    let august = format!("{}-08", year - 1);
    let first: Vec<String> = rows.iter().filter(|r| col(r, "Month") == august).map(|r| col(r, "Published")).collect();
    if first.is_empty() {
        return (uses, events.concat());
    }
    let day = first.iter().min().unwrap().clone();
    let mut ending = base_years(root);
    ending.insert(year - 1);
    let mut latest: BTreeMap<String, &BTreeMap<String, String>> = BTreeMap::new();
    for r in &rows {
        let month = col(r, "Month");
        let (y, m): (i64, i64) = (month[..4].parse().unwrap_or(0), month[5..].parse().unwrap_or(0));
        if month <= august && col(r, "Published") <= day && ending.contains(&(if m <= 8 { y } else { y + 1 })) {
            let newer = latest.get(&month).map(|l| col(r, "Published") > col(l, "Published")).unwrap_or(true);
            if newer {
                latest.insert(month, r);
            }
        }
    }
    for (m, r) in latest {
        events.push(format!("event chained_consumer_price_index({}, {}) = {} on {} attested by bureau_of_labor_statistics\n",
            m, col(r, "Published"), col(r, "Index"), col(r, "Published")));
    }
    (uses, events.concat())
}

/// The years whose chained CPI an adjustment is taken over: 2016, and each later base year the
/// rules name.
pub fn base_years(root: &Path) -> BTreeSet<i64> {
    let mut years = BTreeSet::from([2016]);
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"cost_of_living_adjustment\(\w+, (\d{4})\)").unwrap());
    for f in fs::files_in(&root.join("rules").join("title26")) {
        if f.extension().map(|e| e == "brac").unwrap_or(false) {
            let text = fs::read_to_string(&f).unwrap_or_default();
            for c in re.captures_iter(&text) {
                let y: i64 = c[1].parse().unwrap();
                if y > 2016 {
                    years.insert(y);
                }
            }
        }
    }
    years
}

/// The form's ledger, with what was published added.
pub fn loaded(root: &Path, year: i64, text: &str) -> String {
    if !text.contains("use rules.title26.sec1\n") {
        return text.to_string();
    }
    let (uses, events) = published(root, year);
    text.replacen("use rules.title26.sec1\n", &format!("use rules.title26.sec1\n{}", uses), 1) + &events
}

/// Who attests a fact: the argument its declaration names as competent to.
fn attester(decl: &Decl, args: &[String]) -> String {
    let own: Vec<Option<&Rc<str>>> = decl.atom.args.iter().map(|a| a.var_name()).collect();
    for p in &decl.attesters {
        if let Some(name) = p.var_name() {
            if let Some(i) = own.iter().position(|o| *o == Some(name)) {
                return args.get(i).cloned().unwrap_or_default();
            }
        }
    }
    WHO.into()
}

fn relative(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root).ok().map(|p| p.to_string_lossy().to_string())
}

/// The file under the project root and the line a predicate is declared on, if it is.
fn declared(root: &Path, program: &Program, pred: &str) -> Option<Json> {
    let decl = program.declared(pred)?;
    let name = decl.where_.path.as_ref()?.file_name()?.to_owned();
    for source in &program.sources {
        let Some(path) = &source.path else { continue };
        let path = fs::resolve(path);
        if path.file_name() == Some(&name) {
            if let Some(rel) = relative(root, &path) {
                return Some(json!({"path": rel, "line": decl.where_.line}));
            }
        }
    }
    None
}

fn stub(program: &Program, pred: &str) -> bool {
    program.terms.get(pred).map(|d| d.stub).unwrap_or(false)
}

/// The declaration of what the interview asks: a fact, or a stub.
fn asked<'a>(program: &'a Program, pred: &str) -> Result<&'a Decl, String> {
    if let Some(d) = program.facts.get(pred) {
        return Ok(d);
    }
    if stub(program, pred) {
        return Ok(&program.terms[pred]);
    }
    Err(format!("no fact {}", pred))
}

fn field(name: &str, typ: Option<&Type>, v: Option<&Value>) -> Json {
    let mut out = Map::new();
    out.insert("name".into(), json!(name.replace('_', " ")));
    out.insert("kind".into(), json!(kind(typ)));
    out.insert("describe".into(), json!(describe(typ)));
    out.insert("value".into(), v.map(|v| json!(show(v))).unwrap_or(Json::Null));
    if let (Some(t), None) = (typ, v) {
        if &*t.kind == "one_of" {
            out.insert("choices".into(), Json::Array(t.choices.iter()
                .map(|c| json!({"value": &**c, "label": t.label(c)})).collect()));
        }
    }
    Json::Object(out)
}

fn var_or(e: &Expr, or: &str) -> String {
    e.var_name().map(|n| n.to_string()).unwrap_or_else(|| or.to_string())
}

/// The file under the project root and the line a rule is written on.
fn place_of(root: &Path, program: &Program, ruleset: usize, where_: &Where) -> Map<String, Json> {
    let mut out = Map::new();
    let path = program.sources[ruleset].path.as_ref().map(|p| fs::resolve(p)).unwrap_or_default();
    out.insert("path".into(), json!(relative(root, &path).unwrap_or_else(|| path.to_string_lossy().to_string())));
    out.insert("line".into(), json!(where_.line));
    out
}

/// A question as the page shows it. `facts`: the answers so far, of which those it covers are
/// shown with it when it asks for more.
fn question(root: &Path, program: &Program, q: &Question, why: Option<usize>, chain: &[usize], facts: &[Json])
    -> Result<Json, String> {
    let decl = asked(program, &q.pred)?;
    let args: Vec<Json> = decl.atom.args.iter().enumerate().zip(&q.pattern)
        .map(|((i, a), v)| field(&var_or(a, "_"), decl.type_of(i), v.as_ref())).collect();
    let pattern: Vec<Option<String>> = args.iter().map(|a| a["value"].as_str().map(|s| s.to_string())).collect();
    let given: Vec<Json> = facts.iter().filter(|f| {
        get_str(f, "pred") == &*q.pred
            && pattern.iter().zip(args_of(f)).all(|(p, x)| p.as_ref().map(|p| *p == x).unwrap_or(true))
    }).map(|f| {
        let fa = args_of(f);
        json!({"args": fa.iter().zip(&pattern).filter(|(_, p)| p.is_none()).map(|(x, _)| x.clone()).collect::<Vec<_>>(),
               "value": f.get("value").cloned().unwrap_or(Json::Null)})
    }).collect();
    let none = none_wording(program, &q.pred, &q.pattern);
    let key = format!("{}({})", q.pred, pattern.iter().map(|p| p.clone().unwrap_or_else(|| "?".into())).collect::<Vec<_>>().join(", "));
    let needed_by = why.map(|r| {
        let rule = &program.rules[r];
        let mut m = Map::new();
        m.insert("label".into(), json!(&*rule.label));
        m.extend(place_of(root, program, rule.ruleset, &rule.where_));
        Json::Object(m)
    });
    Ok(json!({
        "pred": &*q.pred, "text": wording(program, &q.pred, &q.pattern), "gloss": decl.gloss, "args": args,
        "none": if none.is_empty() { Json::Null } else { json!(none) }, // what "none" means, if anything
        "value": match &decl.atom.value {
            Expr::Var(n) => field(n, decl.value_type.as_ref(), None),
            _ if matches!(decl.otherwise, Some(Expr::Lit(Value::Bool(true)))) => {
                let yn = Type::of("yes_or_no");
                field("yes_or_no", Some(&yn), None)
            }
            _ => Json::Null,
        },
        "key": key,
        "more": q.more, "given": if q.more { given } else { vec![] },
        "declared": declared(root, program, &q.pred),
        "stub": stub(program, &q.pred),
        "needed_by": needed_by,
        "chain": chain.iter().map(|&r| rule_at(root, program, r)).collect::<Vec<_>>(),
    }))
}

/// A rule as the page names it: its label, and the file and line it is written on.
fn rule_at(root: &Path, program: &Program, r: usize) -> Json {
    let rule = &program.rules[r];
    let mut m = Map::new();
    m.insert("label".into(), json!(&*rule.label));
    m.extend(place_of(root, program, rule.ruleset, &rule.where_));
    Json::Object(m)
}

/// The names the answers have given so far, other than the person's own: to suggest again, as
/// the employer named for wages is the one named for what was withheld.
fn used_names(program: &Program, facts: &[Json]) -> Result<Vec<String>, String> {
    let mut out = BTreeSet::new();
    for f in facts {
        let decl = asked(program, get_str(f, "pred"))?;
        for (i, x) in args_of(f).into_iter().enumerate() {
            let typ = if decl.types.is_empty() { None } else { decl.types.get(i).and_then(|t| t.as_ref()) };
            if kind(typ) == "name" && x != WHO {
                out.insert(x);
            }
        }
    }
    Ok(out.into_iter().collect())
}

fn steps(root: &Path, model: &mut Model, inst: usize) -> Vec<Json> {
    let program = model.program.clone();
    let mut out = vec![];
    for (line, rule) in render_with_rules(model, Of::Inst(inst)) {
        let body = line.trim_start_matches(' ');
        let kind = if body.starts_with('“') {
            "gloss"
        } else if body.contains("[attested by") {
            "fact"
        } else if body.contains("[assumed: its law is not encoded") {
            "stub"
        } else {
            "line"
        };
        let mut item = Map::new();
        item.insert("depth".into(), json!((line.len() - body.len()) / 2));
        item.insert("text".into(), json!(body));
        item.insert("kind".into(), json!(kind));
        let named = rule.map(|n| {
            let (ruleset, where_) = match n {
                Named::Rule(r) => (program.rules[r].ruleset, &program.rules[r].where_),
                Named::Contradiction(c) => (program.contradictions[c].ruleset, &program.contradictions[c].where_),
            };
            (n.cited(&program).label().to_string(), ruleset, where_.clone())
        });
        match named {
            Some((label, ruleset, where_)) if body.contains(&label) => {
                let at = body[..body.find(&label).unwrap()].chars().count();
                item.insert("label".into(), json!(label));
                item.insert("at".into(), json!(at));
                item.extend(place_of(root, &program, ruleset, &where_));
            }
            _ if kind == "fact" || kind == "stub" => {
                // an answer: its name leads to its declaration
                let pred = body.split('(').next().unwrap_or("");
                if let Some(Json::Object(d)) = declared(root, &program, pred) {
                    item.insert("label".into(), json!(pred));
                    item.insert("at".into(), json!(0));
                    item.extend(d);
                }
            }
            _ => {}
        }
        out.push(Json::Object(item));
    }
    out
}

/// An answer as the page sent it, checked and written as the ledger writes it.
fn answered(program: &Program, a: &Json) -> Result<Json, String> {
    let pred = a.get("pred").and_then(|p| p.as_str()).ok_or("an answer names no fact")?;
    let decl = asked(program, pred)?;
    let given: Vec<Json> = a.get("args").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let mut args = vec![];
    for (i, text) in given.iter().take(decl.atom.args.len()).enumerate() {
        let typ = if decl.types.is_empty() { None } else { decl.types.get(i).and_then(|t| t.as_ref()) };
        let month = matches!(&decl.atom.args[i], Expr::Var(n) if &**n == "Month") && kind(typ) == "number";
        let text = text_of(text);
        args.push(read(if month { month_number(&text).unwrap_or(&text) } else { &text }, typ)?);
    }
    let yn = Type::of("yes_or_no");
    let vtype = match &decl.atom.value {
        Expr::Var(_) => decl.value_type.as_ref(),
        _ => Some(&yn),
    };
    let v = a.get("value");
    let value = match v {
        None | Some(Json::Null) => Json::Null,
        Some(Json::String(s)) if s.is_empty() => Json::Null,
        Some(v) => json!(read(&text_of(v), vtype)?),
    };
    let mut out = Map::new();
    out.insert("pred".into(), json!(pred));
    out.insert("args".into(), json!(args));
    out.insert("value".into(), value);
    if stub(program, pred) {
        out.insert("stub".into(), json!(true));
    } else {
        out.insert("by".into(), json!(attester(decl, &args)));
    }
    Ok(Json::Object(out))
}

fn year_of(req: &Json) -> Result<i64, String> {
    match req.get("year") {
        Some(Json::Number(n)) => n.as_i64().ok_or_else(|| format!("invalid year: {}", n)),
        Some(Json::String(s)) => text::strip(s).parse().map_err(|_| format!("invalid literal for int() with base 10: {}", text::repr(s))),
        _ => Err("KeyError: 'year'".into()),
    }
}

fn string_list(v: Option<&Json>) -> Option<Vec<String>> {
    match v {
        Some(Json::String(s)) if !s.is_empty() => Some(vec![s.clone()]),
        Some(Json::Array(a)) => {
            let list: Vec<String> = a.iter().filter_map(|x| x.as_str().filter(|s| !s.is_empty()).map(String::from)).collect();
            if list.is_empty() { None } else { Some(list) }
        }
        _ => None,
    }
}

/// What the page is to show next, as JSON; an error where the rules themselves cannot be read.
pub fn ask(root: &Path, request: &str) -> Result<String, String> {
    let req: Json = serde_json::from_str(request).map_err(|e| e.to_string())?;
    let year = year_of(&req)?;
    let goal = match Goal::of(&req, year) {
        Ok(g) => g,
        Err(e) => return Ok(json!({"problem": e, "goal_problem": true}).to_string()),
    };
    let entries = string_list(req.get("entry")).unwrap_or_else(|| vec!["rules.title26.sec1".to_string()]);
    let rules_dirs = string_list(req.get("rules_dirs")).unwrap_or_else(|| vec!["rules/title26".to_string()]);
    let also = if goal.pred == GOAL && entries.iter().any(|e| e == "rules.title26.sec1") {
        None
    } else {
        declaring_in(root, &goal.pred, &rules_dirs)
    };
    let path: PathBuf = root.join("form.brac"); // never written: the text is handed to the loader
    let open = |text: String| indexmap::IndexMap::from([(path.clone(), text)]);
    let mut uses: Vec<String> = also.into_iter().collect();
    let mut base = lang::load(&path, Some(&open(ledger_for(year, &[], &entries, &uses)))).map_err(|e| e.to_string())?;
    // an answer about a fact these rules do not declare, as any fact may be stated: the file that
    // declares it is used as well, so that what is said counts
    let mut more = false;
    for a in req.get("facts").and_then(|f| f.as_array()).into_iter().flatten() {
        let pred = get_str(a, "pred");
        if asked(&base, pred).is_err() && base.declared(pred).is_none() {
            if let Some(u) = declaring_in(root, pred, &rules_dirs) {
                if !uses.contains(&u) { uses.push(u); more = true; }
            }
        }
    }
    if more {
        base = lang::load(&path, Some(&open(ledger_for(year, &[], &entries, &uses)))).map_err(|e| e.to_string())?;
    }
    // the goal, as the rules have it: a problem with it is the goal's, not an answer's
    let wanted = (|| -> Result<Vec<Option<Value>>, String> {
        if !base.rules.iter().any(|r| r.head.is_some() && &*r.key.pred == goal.pred) && base.declared(&goal.pred).is_none() {
            return Err(format!("the rules neither conclude nor declare {}", goal.pred));
        }
        let decl = base.declared(&goal.pred);
        let arity = decl.map(|d| d.atom.args.len())
            .or_else(|| base.rules.iter().find(|r| &*r.key.pred == goal.pred).map(|r| r.key.args.len()))
            .unwrap_or(goal.args.len());
        if goal.args.len() != arity {
            return Err(format!("{} takes {} arguments, not {}", goal.pred, arity, goal.args.len()));
        }
        let mut wanted = vec![];
        for (i, a) in goal.args.iter().enumerate() {
            wanted.push(match a {
                None => None,
                Some(t) => Some(goal_arg(t, decl.and_then(|d| d.type_of(i)))
                    .map_err(|e| format!("{}, the goal's argument {}", e, i + 1))?),
            });
        }
        Ok(wanted)
    })();
    let wanted = match wanted {
        Ok(w) => w,
        Err(e) => return Ok(json!({"problem": e, "goal_problem": true}).to_string()),
    };
    let checked = (|| -> Result<(Vec<Json>, Vec<(Rc<str>, Vec<Option<Value>>)>), String> {
        let mut facts = vec![];
        for a in req.get("facts").and_then(|f| f.as_array()).into_iter().flatten() {
            facts.push(answered(&base, a)?);
        }
        let mut denied = vec![];
        for d in req.get("denied").and_then(|f| f.as_array()).into_iter().flatten() {
            let mut pattern = vec![];
            for a in d.get("pattern").and_then(|p| p.as_array()).into_iter().flatten() {
                pattern.push(if a.is_null() { None } else { Some(value(&text_of(a))?) });
            }
            denied.push((Rc::from(get_str(d, "pred")), pattern));
        }
        let mut seen = BTreeSet::new();
        for f in &facts {
            let key = format!("{}({})", get_str(f, "pred"), args_of(f).join(", "));
            if !seen.insert(key.clone()) {
                return Err(format!("{} is answered twice: take one back, or give the other a name of its own", key));
            }
        }
        Ok((facts, denied))
    })();
    let (facts, denied) = match checked {
        Ok(x) => x,
        Err(e) => return Ok(json!({"problem": e}).to_string()),
    };
    let text = ledger_for(year, &facts, &entries, &uses);
    let program = Rc::new(lang::load(&path, Some(&open(loaded(root, year, &text)))).map_err(|e| e.to_string())?);
    let mut model = Model::new(program.clone(), None, Suppose::new());
    let pred: &str = &goal.pred;
    let (shown, reached, needed) = {
        let mut interview = Interview::new(&mut model, denied);
        let asked_now = interview.questions(pred, &wanted);
        let (mut shown, mut needed) = (vec![], false);
        for q in &asked_now {
            let chain = interview.chain.get(q).cloned().unwrap_or_default();
            let mut one = question(root, &program, q, interview.why.get(q).copied(), &chain, &facts)?;
            // whether the goal could come to anything were it left blank
            let required = interview.required(pred, &wanted, q);
            needed |= required;
            if let Json::Object(m) = &mut one {
                m.insert("required".into(), json!(required));
            }
            shown.push(one);
        }
        let reached = interview.reached.clone();
        (shown, reached, needed)
    };
    let named = |args: &[Option<Value>]| format!("{}({})", pred,
        args.iter().map(|a| a.as_ref().map(|v| v.to_string()).unwrap_or_else(|| "?".into())).collect::<Vec<_>>().join(", "));
    let mut out = Map::new();
    out.insert("ledger".into(), json!(text));
    out.insert("facts".into(), json!(facts));
    out.insert("goal".into(), json!(named(&wanted)));
    out.insert("goal_args".into(), json!(wanted.iter().map(|a| a.as_ref().map(show)).collect::<Vec<_>>()));
    out.insert("goal_pred".into(), json!(pred));
    // where the goal is written: its declaration, or, for a name only a rule concludes, that rule
    let goal_at = declared(root, &program, pred).or_else(|| program.rules.iter().position(|r| r.head.is_some() && &*r.key.pred == pred)
        .map(|r| rule_at(root, &program, r)));
    out.insert("goal_at".into(), goal_at.unwrap_or(Json::Null));
    // whether it has a value, as an amount does, or only holds or not
    let valued = match program.declared(pred) {
        Some(d) => matches!(d.atom.value, Expr::Var(_)),
        None => program.rules.iter().filter_map(|r| r.head.as_ref()).any(|h| &*h.pred == pred && !matches!(h.value, Expr::Implicit)),
    };
    out.insert("valued".into(), json!(valued));
    out.insert("names".into(), json!(used_names(&program, &facts)?));
    out.insert("questions".into(), Json::Array(shown));
    let mut goal_keys: Vec<Vec<Value>> = vec![];
    // what the goal comes to, once nothing it needs is still asked: what is still asked may be left
    // blank, and what it comes to is what it comes to so
    if !needed {
        // each conclusion the goal comes to: the one, where every argument is known; where some are
        // left open, every one the rules come to, with the arguments that make it
        let keys: Vec<Vec<Value>> = if wanted.iter().all(|w| w.is_some()) {
            vec![wanted.iter().map(|w| w.clone().unwrap()).collect()]
        } else {
            let atom = lang::Atom {
                pred: pred.into(),
                args: wanted.iter().map(|w| w.clone().map(Expr::Lit).unwrap_or(Expr::Wild)).collect(),
                value: Expr::Wild,
            };
            let mut keys: Vec<Vec<Value>> = vec![];
            for (inst, _) in model.lookup(&atom, &Default::default()).unwrap_or_default() {
                let args = model.insts[inst].args.to_vec();
                if !keys.contains(&args) {
                    keys.push(args);
                }
            }
            // A term the rules work out only for the arguments it is asked of, as age_at_close is,
            // has none to be found where they are left open: it is asked of each the answers name
            // (and you), as the goal's declaration types them, at most a few hundred at once.
            let decl = program.declared(pred);
            let mut names: Vec<String> = vec![WHO.to_string()];
            for f in &facts {
                for a in args_of(f) {
                    if !names.contains(&a) {
                        names.push(a);
                    }
                }
            }
            let mut tried: Vec<Vec<Value>> = vec![vec![]];
            for (i, w) in wanted.iter().enumerate() {
                let each: Vec<Value> = match w {
                    Some(v) => vec![v.clone()],
                    None => names.iter().filter_map(|n| goal_arg(n, decl.and_then(|d| d.type_of(i))).ok()).collect(),
                };
                tried = tried.into_iter()
                    .flat_map(|so_far| each.iter().map(move |v| { let mut next = so_far.clone(); next.push(v.clone()); next }))
                    .take(400).collect();
            }
            for args in tried {
                if keys.contains(&args) {
                    continue;
                }
                let atom = lang::Atom { pred: pred.into(), args: args.iter().cloned().map(Expr::Lit).collect(), value: Expr::Wild };
                if !model.lookup(&atom, &Default::default()).unwrap_or_default().is_empty() {
                    keys.push(args);
                }
            }
            keys
        };
        goal_keys = keys.clone();
        let mut found = vec![];
        for key in &keys {
            found.push(concluded(root, &mut model, pred, key));
        }
        if let [one] = &found[..] {
            if wanted.iter().all(|w| w.is_some()) {
                for k in ["decided", "holds", "amount", "issues", "proof", "assumed"] {
                    out.insert(k.into(), one[k].clone());
                }
            }
        }
        out.insert("found".into(), Json::Array(found));
    }
    out.insert("bound".into(), bound(root, &mut model, pred, &goal_keys, reached));
    Ok(Json::Object(out).to_string())
}

/// What each rule on the way to the goal binds its variables to, for the page to write in its lines:
/// where the walk stopped in it to ask something, as the interview found it; and, over that, where it
/// holds, in each application of it the goal's conclusions rest on, the first of each rule's.
fn bound(root: &Path, model: &mut Model, pred: &str, keys: &[Vec<Value>], reached: IndexMap<usize, (Env, usize)>) -> Json {
    // each rule, what its variables are bound to, and how far down its body the walk came
    let mut by_rule: IndexMap<usize, (Env, usize)> = reached;
    let mut todo: Vec<usize> = vec![];
    for key in keys {
        if let Some(cell) = model.cell(pred, key) {
            todo.extend(cell.holding.iter().copied());
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut held: IndexMap<usize, Env> = IndexMap::new();
    while let Some(i) = todo.pop() {
        if !seen.insert(i) || seen.len() > 2000 {
            continue;
        }
        let inst = &model.insts[i];
        if let Some(r) = inst.rule {
            held.entry(r).or_insert_with(|| inst.env.clone());
        }
        for g in &inst.premises {
            match g {
                Ground::Read(j) => todo.push(*j),
                Ground::Total { insts, .. } => todo.extend(insts.iter().copied()),
                _ => {}
            }
        }
    }
    for (r, env) in held {
        by_rule.insert(r, (env, usize::MAX));
    }
    let program = model.program.clone();
    Json::Array(by_rule.into_iter().map(|(r, (env, upto))| {
        let mut m = match rule_at(root, &program, r) { Json::Object(m) => m, _ => Map::new() };
        let vars: Map<String, Json> = env.0.iter().map(|(n, v)| (n.to_string(), json!(show(v)))).collect();
        m.insert("env".into(), Json::Object(vars));
        m.insert("held".into(), json!(premises_held(model, r, &env, upto)));
        Json::Object(m)
    }).collect())
}

/// Which premises of a rule hold with its variables bound as they are, each by its place in the
/// body: a fact or term found, a comparison true, or, for a `not`, nothing found; of those before
/// `upto` only, where the walk stopped to ask, since what comes after it waits on the answer.
fn premises_held(model: &mut Model, rule: usize, env: &Env, upto: usize) -> Vec<usize> {
    let program = model.program.clone();
    let mut out = vec![];
    for (i, p) in program.rules[rule].body.iter().enumerate().take(upto) {
        let holds = match p {
            lang::Premise::Atom(a) => match model.lookup(a, env) {
                Ok(hits) if !hits.is_empty() => hits.iter().any(|(inst, _)| model.insts[*inst].final_ == Some(IN)),
                Ok(_) => matches!(model.by_default(a, &Step::new(env.clone())), Ok(Some(_))),
                Err(_) => false,
            },
            lang::Premise::Not(a, where_) => match model.lookup(a, env) {
                Ok(hits) if !hits.is_empty() => !hits.into_iter().any(|(inst, nxt)| model.insts[inst].final_ == Some(IN)
                    && !matches!(model.verdicts(where_, &nxt), Ok(v) if v.contains(&Tri::False))),
                Ok(_) => !(matches!(a.value, Expr::Implicit)
                    && matches!(model.by_default(a, &Step::new(env.clone())), Ok(Some(def))
                        if matches!(def.premises.last(), Some(Ground::Otherwise { .. }))
                            && !matches!(model.verdicts(where_, &def.env), Ok(v) if v.contains(&Tri::False)))),
                Err(_) => false,
            },
            lang::Premise::Cond(c) => matches!(model.condition(c, &mut Step::new(env.clone())), Ok(Tri::True)),
            lang::Premise::Scoped(a, scope) => model.scoped_steps(a, scope, Step::new(env.clone()))
                .is_ok_and(|steps| steps.iter().any(|(s, fail)| fail.is_none() && s.issues.is_empty())),
            lang::Premise::Judged(..) => false,
        };
        if holds {
            out.push(i);
        }
    }
    out
}

/// What the rules conclude of pred(args), as the page shows it: whether it is decided, whether it
/// holds and with what value, what is still open, the proof, and what it rests on that is assumed.
fn concluded(root: &Path, model: &mut Model, pred: &str, args: &[Value]) -> Json {
    let cell = model.cell(pred, args);
    let mut proof = vec![];
    let (mut decided, mut holds, mut amount, mut issues) = (false, false, Json::Null, vec![]);
    let held = cell.as_ref().map(|c| !c.holding.is_empty()).unwrap_or(false);
    if held {
        let cell = cell.as_ref().unwrap();
        for &inst in &cell.holding {
            proof.extend(steps(root, model, inst));
        }
        if let Some(w) = model.winner(cell) {
            decided = true;
            holds = !matches!(model.insts[w].value, Some(Value::Bool(false)));
            amount = model.insts[w].value.as_ref().filter(|v| !matches!(v, Value::Bool(_)))
                .map(|v| json!(show(v))).unwrap_or(Json::Null);
        }
        let texts: BTreeSet<String> = model.cell_issues(cell).iter().map(|i| i.text.clone()).collect();
        issues = texts.into_iter().collect();
    } else if let Ok(Some(w)) = model.otherwise_instance(pred, args) {
        proof.extend(steps(root, model, w));
        decided = true;
        holds = !matches!(model.insts[w].value, Some(Value::Bool(false)));
        amount = model.insts[w].value.as_ref().filter(|v| !matches!(v, Value::Bool(_)))
            .map(|v| json!(show(v))).unwrap_or(Json::Null);
    } else {
        decided = true; // nothing concludes it: it does not hold
    }
    // what it rests on that is assumed, because the law that would work it out is not encoded
    let mut assumed: Vec<String> = vec![];
    for s in &proof {
        if s["kind"] == "stub" {
            let t = s["text"].as_str().unwrap_or("").split("    [").next().unwrap_or("").to_string();
            if !assumed.contains(&t) {
                assumed.push(t);
            }
        }
    }
    json!({
        "shown": format!("{}({})", pred, args.iter().map(|a| a.to_string()).collect::<Vec<_>>().join(", ")),
        "decided": decided, "holds": holds, "amount": amount, "issues": issues, "proof": proof, "assumed": assumed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_typed() {
        let d = |t: &str| { let (n, d, e) = decimal(t).unwrap(); dollars(n, &d, e) };
        assert_eq!(d("62000"), "$62,000.00");
        assert_eq!(d("1.005"), "$1.00");
        assert_eq!(d("1.015"), "$1.02");
        assert_eq!(d("-3.5"), "$-3.50");
        assert_eq!(d(".5"), "$0.50");
        let p = |t: &str| { let (n, d, e) = decimal(t).unwrap(); plain_number(n, &d, e) };
        assert_eq!(p("1.50"), "1.5");
        assert_eq!(p("100"), "100");
        assert_eq!(p("0.00"), "0");
        assert_eq!(p("1e3"), "1000");
        assert_eq!(p("0.025"), "0.025");
        assert!(decimal("abc").is_none());
        assert_eq!(to_name("Acme Corp.").unwrap(), "acme_corp");
        assert!(to_name("3m").is_err());
    }
}
