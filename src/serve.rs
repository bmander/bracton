//! A generic interface, built from the declarations alone.
//!
//! ```text
//! bracton serve LEDGER [--port 8765]
//! ```
//!
//! Serves one page on this machine only. It shows what is owed and why, asks the open questions,
//! and records events, answers and challenges by appending them to LEDGER. Every change is checked
//! by reading the program again, and taken back if it does not load.
//!
//! The page and its data come from the rules: each declared fact is a form, its types choose the
//! fields, who may attest it chooses the attesters, and each judgment's question is asked of the
//! party it names.

use crate::cli::{headline, outstanding, what_if};
use crate::date::Date;
use crate::engine::{Cell, Model, Suppose};
use crate::lang::{self, Atom, Decl, Expr, Program};
use crate::proof::{decisions_in, describe_event, render_with_rules, Of};
use crate::text;
use crate::types::Type;
use crate::values::{show, Qty, Value};
use crate::where_::Where;
use serde_json::{json, Map, Value as Json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

pub const PAGE: &str = include_str!("ui.html");

// ---------------------------------------------------------------- what the page is told

pub fn type_info(typ: Option<&Type>) -> Json {
    let Some(typ) = typ else { return json!({"kind": "any"}) };
    let mut info = Map::new();
    info.insert("kind".into(), json!(&*typ.kind));
    info.insert("text".into(), json!(typ.to_string()));
    if &*typ.kind == "one_of" {
        info.insert("choices".into(), json!(typ.choices.iter().map(|c| c.to_string()).collect::<Vec<_>>()));
    }
    if &*typ.kind == "unit" && typ.units.len() == 1 && typ.units[0].1 == 1 {
        let unit = &typ.units[0].0;
        info.insert("unit".into(), json!(&*unit.name));
        info.insert("sign".into(), json!(&*unit.written));
    }
    Json::Object(info)
}

/// Who a clause names: an argument of the declaration, or a fixed party.
fn party_of(pattern: &Expr, decl: &Decl) -> Json {
    if let Expr::Var(_) = pattern {
        if let Some(i) = decl.atom.args.iter().position(|a| a == pattern) {
            return json!({"arg": i});
        }
    }
    if let Expr::Lit(v) = pattern {
        return json!({"party": show(v)});
    }
    json!({})
}

/// For each (predicate, position), the symbols already used there: in the ledger and in the
/// rules. A field offers them, without insisting.
fn suggestions(program: &Program) -> Json {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut add = |pred: &str, i: usize, v: Option<&Value>| {
        if let Some(Value::Sym(name)) = v {
            found.entry(format!("{}/{}", pred, i)).or_default().insert(name.to_string());
        }
    };
    for e in &program.events {
        for (i, a) in e.atom.args.iter().chain([&e.atom.value]).enumerate() {
            add(&e.atom.pred, i, a.lit_value());
        }
    }
    let answered = program.answers.iter().map(|a| &a.atom);
    for atom in answered.chain(program.challenges.iter().map(|c| &c.atom)) {
        for (i, x) in atom.args.iter().enumerate() {
            add(&atom.pred, i, x.lit_value());
        }
    }
    for r in &program.rules {
        for (atom, _) in lang::body_atoms(&r.body) {
            for (i, x) in atom.args.iter().chain([&atom.value]).enumerate() {
                if let Expr::Lit(v) = x {
                    add(&atom.pred, i, Some(v));
                }
            }
        }
    }
    // Sorted by key.
    Json::Object(found.into_iter().map(|(k, v)| (k, json!(v.into_iter().collect::<Vec<_>>()))).collect())
}

fn parties(program: &Program) -> Json {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for e in &program.events {
        out.extend(e.attested.iter().map(|(who, _)| show(who)));
        if let Some(decl) = program.facts.get(&e.atom.pred) {
            for (a, t) in e.atom.args.iter().zip(&decl.types) {
                if let (Some(t), Some(v)) = (t, a.lit_value()) {
                    if &*t.kind == "party" {
                        out.insert(show(v));
                    }
                }
            }
        }
    }
    for a in &program.answers {
        out.insert(show(&a.by));
        out.insert(show(&a.for_));
    }
    for s in &program.sources {
        out.extend(s.parties.iter().map(show));
    }
    json!(out.into_iter().collect::<Vec<_>>())
}

fn arg_name(e: &Expr) -> String {
    match e {
        Expr::Var(n) => n.to_string(),
        _ => String::new(),
    }
}

fn decl_args(decl: &Decl) -> Json {
    Json::Array(decl.atom.args.iter().enumerate()
        .map(|(i, a)| json!({"name": arg_name(a), "type": type_info(decl.type_of(i))})).collect())
}

fn decl_value(decl: &Decl) -> Json {
    match &decl.atom.value {
        Expr::Var(n) => json!({"name": &**n, "type": type_info(decl.value_type.as_ref())}),
        _ => Json::Null,
    }
}

fn sorted_decls(table: &indexmap::IndexMap<Rc<str>, Decl>) -> Vec<(&Rc<str>, &Decl)> {
    let mut all: Vec<_> = table.iter().collect();
    all.sort_by(|a, b| a.0.cmp(b.0));
    all
}

fn declarations(program: &Program) -> Json {
    let facts: Vec<Json> = sorted_decls(&program.facts).into_iter().map(|(pred, d)| json!({
        "pred": &**pred, "gloss": d.gloss, "where": d.where_.to_string(), "args": decl_args(d),
        "value": decl_value(d),
        "attesters": d.attesters.iter().map(|p| party_of(p, d)).collect::<Vec<_>>()})).collect();
    let judgments: Vec<Json> = sorted_decls(&program.judgments).into_iter().map(|(pred, d)| json!({
        "pred": &**pred, "question": d.question, "where": d.where_.to_string(), "args": decl_args(d),
        "value": decl_value(d),
        "answered_by": party_of(&d.answered_by, d), "open_to": party_of(&d.open_to, d),
        "settled_by": party_of(&d.settled_by, d)})).collect();
    json!({"facts": facts, "judgments": judgments})
}

/// A proof as lines for the page: how deep each is, what it is, and the text it cites.
pub fn proof_lines(model: &mut Model, inst: usize) -> Vec<Json> {
    let program = model.program.clone();
    let mut out = vec![];
    for (line, rule) in render_with_rules(model, Of::Inst(inst)) {
        let body = line.trim_start_matches(' ');
        let depth = (line.len() - body.len()) / 2;
        let kind = if body.starts_with('“') {
            "gloss"
        } else if body.contains("[attested by") {
            "fact"
        } else if body.contains("?  ") {
            "judgment"
        } else {
            "line"
        };
        let mut item = Map::new();
        item.insert("depth".into(), json!(depth));
        item.insert("text".into(), json!(body));
        item.insert("kind".into(), json!(kind));
        if let Some(named) = rule {
            let cited = named.cited(&program);
            if body.contains(cited.label()) {
                item.insert("label".into(), json!(cited.label()));
                item.insert("url".into(), json!(cited.url(&program)));
            }
        }
        out.push(Json::Object(item));
    }
    out
}

fn show_or_none(v: Option<&Value>) -> Json {
    v.map(|v| json!(show(v))).unwrap_or(Json::Null)
}

fn obligation(model: &mut Model, key: &[Value], cell: &Cell, as_of: Option<Date>) -> Json {
    let left = outstanding(model, key);
    let winner = model.winner(cell);
    let mut issues: Vec<_> = model.cell_issues(cell).into_iter().collect();
    issues.sort_by(|a, b| a.text.cmp(&b.text));
    let mut proof = vec![];
    for &inst in &cell.holding {
        proof.extend(proof_lines(model, inst));
    }
    let (amount, due) = match winner {
        Some(w) => (show_or_none(model.insts[w].value.as_ref()), show_or_none(model.insts[w].due.as_ref())),
        None => (Json::Null, Json::Null),
    };
    let mut view = Map::new();
    view.insert("key".into(), json!(key.iter().map(show).collect::<Vec<_>>()));
    view.insert("headline".into(), json!(headline(model, key, cell)));
    view.insert("debtor".into(), json!(show(&key[0])));
    view.insert("creditor".into(), json!(show(&key[1])));
    view.insert("kind".into(), json!(show(&key[2])));
    view.insert("period".into(), json!(show(&key[3])));
    view.insert("decided".into(), json!(winner.is_some()));
    view.insert("amount".into(), amount);
    view.insert("due".into(), due);
    view.insert("issues".into(), Json::Array(issues.iter().map(|i| json!({"kind": i.kind, "text": i.text})).collect()));
    view.insert("proof".into(), Json::Array(proof));
    let mut state = Json::Null;
    if let (Some(w), Some(left)) = (winner, left) {
        let (amount, units) = match &left {
            Value::Qty(q) => (Some(q.amount.clone()), Some(q.units.clone())),
            Value::Num(n) => (Some(n.clone()), None),
            _ => (None, None),
        };
        state = json!(match amount {
            None => "left undecided".to_string(),
            Some(a) if a.signum() < 0 => {
                let neg = a.neg();
                format!("overpaid by {}", show(&match units {
                    Some(u) => Value::Qty(Qty::new(neg, u)),
                    None => Value::Num(neg),
                }))
            }
            Some(a) if a.is_zero() => "discharged".to_string(),
            Some(_) => {
                let due = model.insts[w].due.as_ref().and_then(|d| d.as_date());
                view.insert("overdue".into(), json!(matches!((as_of, due), (Some(a), Some(d)) if d < a)));
                format!("{} outstanding", show(&left))
            }
        });
        let contested = decisions_in(model, w).iter()
            .any(|d| model.contested.contains_key(&(d.pred.clone(), d.args.clone())));
        view.insert("contested".into(), json!(contested));
    }
    view.insert("state".into(), state);
    Json::Object(view)
}

fn party_text(v: Option<Value>) -> String {
    v.map(|v| show(&v)).unwrap_or_else(|| "None".into())
}

fn questions(model: &Model) -> Json {
    let program = model.program.clone();
    let issues = model.open_issues();
    let mut open = vec![];
    for issue in &issues {
        let mut q = Map::new();
        q.insert("kind".into(), json!(issue.kind));
        q.insert("text".into(), json!(issue.text));
        q.insert("pred".into(), json!(&*issue.pred));
        q.insert("args".into(), json!(issue.args.iter().map(show).collect::<Vec<_>>()));
        if issue.kind == "judgment" {
            let decl = &program.judgments[&issue.pred];
            for (name, pattern) in [("answered_by", &decl.answered_by), ("open_to", &decl.open_to),
                                    ("settled_by", &decl.settled_by)] {
                q.insert(name.into(), json!(party_text(Model::resolve_party(pattern, decl, &issue.args))));
            }
            q.insert("what_if".into(), json!(what_if(model, &issue.pred, &issue.args)));
            if decl.asks_value() {
                q.insert("value".into(), type_info(decl.value_type.as_ref()));
            }
        }
        open.push(Json::Object(q));
    }
    let mut contested = vec![];
    for ((pred, args), challenges) in &model.contested {
        let a = &program.answers[model.answers[&(pred.clone(), args.clone())]];
        let decl = &program.judgments[pred];
        contested.push(json!({
            "text": model.question(pred, args), "pred": &**pred,
            "args": args.iter().map(show).collect::<Vec<_>>(),
            "answer": show(&a.answer), "by": show(&a.by), "for": show(&a.for_), "because": a.because,
            "settled_by": party_text(Model::resolve_party(&decl.settled_by, decl, args)),
            "challenges": challenges.iter().map(|&c| {
                let c = &program.challenges[c];
                json!({"by": show(&c.by), "on": c.on.to_string(), "because": c.because})
            }).collect::<Vec<_>>(),
            "what_if": what_if(model, pred, args)}));
    }
    let mut moot: Vec<String> = model.asked.iter().filter(|i| !issues.contains(i)).map(|i| i.text.clone()).collect();
    moot.sort();
    json!({"open": open, "contested": contested, "not_needed": moot})
}

pub fn lang_text(atom: &Atom) -> String {
    let args: Vec<String> = atom.args.iter().map(|a| a.lit_value().map(show).unwrap_or_default()).collect();
    let mut text = format!("{}({})", atom.pred, args.join(", "));
    if let Expr::Lit(v) = &atom.value {
        if !matches!(v, Value::Bool(true)) {
            text += &format!(" = {}", show(v));
        }
    }
    text
}

fn ledger(program: &Program) -> Json {
    let mut out: Vec<(String, String, Json)> = vec![];
    for e in &program.events {
        let on = e.on.map(|d| d.to_string()).unwrap_or_else(|| "None".into());
        out.push((on.clone(), e.where_.to_string(), json!({"where": e.where_.to_string(), "on": on, "kind": "event",
            "text": lang_text(&e.atom), "by": describe_event(e)})));
    }
    for a in &program.answers {
        out.push((a.on.to_string(), a.where_.to_string(), json!({"where": a.where_.to_string(), "on": a.on.to_string(),
            "kind": "answer", "text": format!("{}? {}", lang_text(&a.atom), show(&a.answer)),
            "by": format!("by {} for {}: {}", show(&a.by), show(&a.for_), a.because)})));
    }
    for c in &program.challenges {
        out.push((c.on.to_string(), c.where_.to_string(), json!({"where": c.where_.to_string(), "on": c.on.to_string(),
            "kind": "challenge", "text": format!("{}?", lang_text(&c.atom)),
            "by": format!("challenged by {}: {}", show(&c.by), c.because)})));
    }
    out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    Json::Array(out.into_iter().map(|x| x.2).collect())
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// Everything the page shows, as of a day.
pub fn snapshot(path: &Path, as_of: Option<Date>) -> Json {
    let program = match lang::load(path, None) {
        Ok(p) => Rc::new(p),
        Err(e) => return json!({"error": e.to_string(), "file": file_name(path)}),
    };
    let mut model = Model::new(program.clone(), as_of, Suppose::new());
    let main = program.main();
    let mut obligations = vec![];
    for (k, c) in model.obligations() {
        obligations.push(obligation(&mut model, &k, &c, as_of));
    }
    json!({
        "file": file_name(path), "title": main.title, "kind": main.kind,
        "as_of": as_of.map(|d| d.to_string()), "warnings": model.warnings.iter().map(|w| w.to_string()).collect::<Vec<_>>(),
        "obligations": obligations,
        "questions": questions(&model), "ledger": ledger(&program),
        "declarations": declarations(&program), "suggestions": suggestions(&program),
        "parties": parties(&program)})
}

// ---------------------------------------------------------------- writing to the ledger

#[derive(Clone, Debug, PartialEq)]
pub struct Refused(pub String);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

/// A value from the page as text: a string as it is, true and false capitalised, a number as written.
fn text_of(v: Option<&Json>) -> String {
    match v {
        None | Some(Json::Null) => "None".into(),
        Some(Json::String(s)) => s.clone(),
        Some(Json::Bool(b)) => (if *b { "True" } else { "False" }).into(),
        Some(Json::Number(n)) => n.to_string(),
        Some(other) => other.to_string(),
    }
}

/// And quoted, if it is a string.
fn repr_of(v: Option<&Json>) -> String {
    match v {
        Some(Json::String(s)) => text::repr(s),
        other => text_of(other),
    }
}

fn get<'a>(data: &'a Json, key: &str) -> Option<&'a Json> {
    data.get(key)
}

/// A field that defaults to "" when absent.
fn field(data: &Json, key: &str) -> String {
    match get(data, key) {
        None => String::new(),
        v => text_of(v),
    }
}

/// One value, as it would be written in a ledger. Refuses anything that is not one value, so
/// that nothing typed into a field can add a block of its own.
pub fn literal(text: &str, typ: Option<&Json>) -> Result<String, Refused> {
    let text = text::strip(text);
    if typ.and_then(|t| t.get("kind")).and_then(|k| k.as_str()) == Some("text") {
        if text.contains('"') || text.chars().any(|c| !text::is_printable(c)) {
            return Err(Refused("text cannot hold a double quote or a control character".into()));
        }
        return Ok(format!("\"{}\"", text));
    }
    if text.is_empty() {
        return Err(Refused("a value is missing".into()));
    }
    if text.chars().any(|c| !text::is_printable(c)) || text.contains('#') || text.contains('"') {
        return Err(Refused(format!("{} is not one value", text::repr(text))));
    }
    let place = Where::words("the form");
    let mut t = lang::Tokens::new(text, &place, true).map_err(|e| Refused(e.to_string()))?;
    let parsed = lang::parse_factor(&mut t).and_then(|e| lang::ground_term(&e, &place)).and_then(|_| t.end());
    if let Err(e) = parsed {
        let s = e.to_string();
        let last = s.split_once(": ").map(|x| x.1.to_string()).unwrap_or(s);
        return Err(Refused(format!("{}: {}", text::repr(text), last)));
    }
    Ok(text.to_string())
}

pub fn reason(text: &str) -> Result<String, Refused> {
    literal(text, Some(&json!({"kind": "text"})))
}

pub fn day(v: Option<&Json>) -> Result<String, Refused> {
    let text = text_of(v);
    Date::parse(text::strip(&text)).map(|d| d.to_string()).map_err(|_| Refused(format!("{} is not a date", repr_of(v))))
}

fn atom_text(program: &Program, table: &indexmap::IndexMap<Rc<str>, Decl>, data: &Json) -> Result<String, Refused> {
    let pred = field(data, "pred");
    let Some(decl) = table.get(pred.as_str()) else {
        return Err(Refused(format!("nothing declares {}", text::repr(&pred))));
    };
    let _ = program;
    let given: Vec<Json> = match get(data, "args") {
        Some(Json::Array(a)) => a.clone(),
        Some(Json::String(s)) if !s.is_empty() => s.chars().map(|c| json!(c.to_string())).collect(),
        _ => vec![],
    };
    if given.len() != decl.atom.args.len() {
        return Err(Refused(format!("{} takes {} argument(s)", pred, decl.atom.args.len())));
    }
    let mut args = vec![];
    for (i, v) in given.iter().enumerate() {
        args.push(literal(&text_of(Some(v)), Some(&type_info(decl.type_of(i))))?);
    }
    let mut text = format!("{}({})", pred, args.join(", "));
    if let (Some(v), Expr::Var(_)) = (get(data, "value"), &decl.atom.value) {
        if !v.is_null() {
            text += &format!(" = {}", literal(&text_of(Some(v)), Some(&type_info(decl.value_type.as_ref())))?);
        }
    }
    Ok(text)
}

/// The text of an entry for the ledger: an event, an answer or a challenge.
pub fn entry(program: &Program, data: &Json) -> Result<String, Refused> {
    let kind = get(data, "kind");
    let on = day(Some(get(data, "on").unwrap_or(&json!(""))))?;
    match kind.and_then(|k| k.as_str()) {
        Some("event") => {
            let mut attested = vec![];
            if let Some(Json::Array(all)) = get(data, "attested") {
                for a in all {
                    let who = literal(&field(a, "who"), None)?;
                    let how = text::strip(&field(a, "via")).to_string();
                    attested.push(if how.is_empty() { who } else { format!("{} via {}", who, reason(&how)?) });
                }
            }
            if attested.is_empty() {
                return Err(Refused("say who attests it".into()));
            }
            Ok(format!("event {} on {}\n    attested by {}", atom_text(program, &program.facts, data)?, on,
                attested.join(", ")))
        }
        Some("answer") => {
            let decl = program.judgments.get(field(data, "pred").as_str());
            let yes = if decl.map(|d| d.asks_value()).unwrap_or(false) {
                let decl = decl.unwrap();
                Some(literal(&field(data, "answer"), Some(&type_info(decl.value_type.as_ref())))?)
            } else {
                match text_of(get(data, "answer")).as_str() {
                    "yes" => Some("yes".to_string()),
                    "no" => Some("no".to_string()),
                    _ => None,
                }
            };
            let Some(yes) = yes else { return Err(Refused("an answer is yes or no".into())) };
            let atom = atom_text(program, &program.judgments, data)?;
            Ok(format!("answer {} is {} on {}\n    by {} for {} because {}", atom, yes, on,
                literal(&field(data, "by"), None)?, literal(&field(data, "for"), None)?, reason(&field(data, "because"))?))
        }
        Some("challenge") => {
            let atom = atom_text(program, &program.judgments, data)?;
            Ok(format!("challenge {} on {}\n    by {} because {}", atom, on, literal(&field(data, "by"), None)?,
                reason(&field(data, "because"))?))
        }
        _ => Err(Refused(format!("cannot record a {}", repr_of(kind)))),
    }
}

/// Append an entry to the ledger, keeping it only if the whole program still loads.
pub fn record(path: &Path, data: &Json) -> Result<String, Refused> {
    let program = Rc::new(lang::load(path, None).map_err(|e| Refused(e.to_string()))?);
    let main = program.main();
    if main.kind != "ledger" && main.kind != "case" {
        return Err(Refused(format!("{} is a {} file, not a ledger", file_name(path), main.kind)));
    }
    if !data.is_object() {
        return Err(Refused("expected an object".into()));
    }
    let text = entry(&program, data)?;
    let warned: HashSet<String> = Model::plain(program.clone()).warnings.iter().map(|w| w.to_string()).collect();
    let before = std::fs::read_to_string(path).map_err(|e| Refused(e.to_string()))?;
    let write = |text: &str| std::fs::write(path, text).map_err(|e| Refused(e.to_string()));
    write(&format!("{}\n\n{}\n", before.trim_end_matches('\n'), text))?;
    let new: Vec<String> = match lang::load(path, None) {
        Ok(p) => Model::plain(Rc::new(p)).warnings.iter().map(|w| w.to_string()).filter(|w| !warned.contains(w)).collect(),
        Err(e) => {
            write(&before)?;
            return Err(Refused(e.to_string()));
        }
    };
    if !new.is_empty() {
        // What the engine would ignore, or warn of, is not worth writing down.
        write(&before)?;
        return Err(Refused(new.join("; ")));
    }
    Ok(text)
}

// ---------------------------------------------------------------- the server

/// What answers requests for one ledger: only from this machine, and only with its token.
pub struct Handler {
    pub path: PathBuf,
    pub token: String,
    pub hosts: [String; 2],
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    pub kind: &'static str,
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        422 => "Unprocessable Entity",
        _ => "",
    }
}

fn json_response(status: u16, data: Json) -> Response {
    Response { status, body: data.to_string().into_bytes(), kind: "application/json" }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(n) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn same_text(a: &str, b: &str) -> bool {
    // the same length and bytes, compared without stopping early
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl Handler {
    pub fn new(path: &Path, token: &str, port: u16) -> Handler {
        Handler {
            path: path.to_path_buf(), token: token.to_string(),
            hosts: [format!("127.0.0.1:{}", port), format!("localhost:{}", port)],
        }
    }

    fn allowed(&self, headers: &[(String, String)], api: bool) -> Option<Response> {
        let header = |name: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
        // Only this machine, by name: a page elsewhere cannot rebind a name to it.
        if !header("Host").map(|h| self.hosts.iter().any(|x| x == h)).unwrap_or(false) {
            return Some(json_response(403, json!({"error": "unknown host"})));
        }
        if api && !same_text(header("X-Bracton-Token").unwrap_or(""), &self.token) {
            return Some(json_response(403, json!({"error": "missing token"})));
        }
        None
    }

    /// The answer to one request.
    pub fn respond(&self, method: &str, target: &str, headers: &[(String, String)], body: &[u8]) -> Response {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let path = path.split_once('#').map(|x| x.0).unwrap_or(path);
        match (method, path) {
            ("GET", "/") => self.allowed(headers, false).unwrap_or_else(|| Response {
                status: 200, body: PAGE.replace("__TOKEN__", &self.token).into_bytes(), kind: "text/html; charset=utf-8",
            }),
            ("GET", "/api/state") => self.allowed(headers, true).unwrap_or_else(|| {
                let as_of = query.split('&').filter_map(|kv| kv.split_once('='))
                    .find(|(k, _)| percent_decode(k) == "as_of").map(|(_, v)| percent_decode(v))
                    .and_then(|t| Date::parse(&t).ok());
                json_response(200, snapshot(&self.path, as_of))
            }),
            ("POST", "/api/record") => self.allowed(headers, true).unwrap_or_else(|| {
                let data: Json = if body.is_empty() {
                    json!({})
                } else {
                    match serde_json::from_slice(body) {
                        Ok(d) => d,
                        Err(e) => return json_response(422, json!({"error": e.to_string()})),
                    }
                };
                match record(&self.path, &data) {
                    Ok(text) => json_response(200, json!({"recorded": text})),
                    Err(e) => json_response(422, json!({"error": e.0})),
                }
            }),
            ("GET", _) | ("POST", _) => json_response(404, json!({"error": "not found"})),
            _ => json_response(400, json!({"error": "unsupported method"})),
        }
    }

    /// Read one request from a connection and answer it.
    pub fn handle(&self, stream: TcpStream) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        let Ok(mut writer) = stream.try_clone() else { return };
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let mut parts = line.split_whitespace();
        let (method, target) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("/").to_string());
        let mut headers = vec![];
        loop {
            let mut h = String::new();
            match reader.read_line(&mut h) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let h = h.trim_end_matches(['\r', '\n']);
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                headers.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        let length = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Content-Length")).map(|(_, v)| v.clone());
        let response = match length.as_deref().unwrap_or("0").parse::<usize>() {
            Err(e) if method == "POST" => json_response(422, json!({"error": e.to_string()})),
            size => {
                let mut body = vec![0u8; size.unwrap_or(0).min(100_000)];
                if reader.read_exact(&mut body).is_err() {
                    body.clear();
                }
                self.respond(&method, &target, &headers, &body)
            }
        };
        let head = format!(
            "HTTP/1.0 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
             X-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; \
             style-src 'unsafe-inline'; connect-src 'self'\r\nConnection: close\r\n\r\n",
            response.status, reason_phrase(response.status), response.kind, response.body.len());
        let _ = writer.write_all(head.as_bytes());
        let _ = writer.write_all(&response.body);
        let _ = writer.flush();
    }

    /// Answer connections, one at a time, for as long as the listener lasts.
    pub fn run(&self, listener: TcpListener) {
        for stream in listener.incoming().flatten() {
            self.handle(stream);
        }
    }
}

/// A secret for this run: 24 random bytes, written as URL-safe base64.
pub fn token() -> String {
    let mut bytes = [0u8; 24];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut bytes);
    } else {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let mut x = seed ^ (std::process::id() as u128) << 64;
        for b in bytes.iter_mut() {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *b = (x >> 64) as u8;
        }
    }
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (chunk[1] as u32) << 8 | chunk[2] as u32;
        for k in (0..4).rev() {
            out.push(ALPHABET[((n >> (6 * k)) & 63) as usize] as char);
        }
    }
    out
}

/// Serve a ledger until stopped. The exit code, or an error in the program.
pub fn serve(file: &str, port: u16, open_browser: bool, err: &mut dyn Write) -> Result<i32, lang::LangError> {
    let path = crate::fs::resolve(Path::new(file));
    let program = lang::load(&path, None)?;
    let kind = &program.main().kind;
    if kind != "ledger" && kind != "case" {
        let _ = writeln!(err, "{} is a {} file: serve a ledger that uses it", file_name(&path), kind);
        return Ok(1);
    }
    let token = token();
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            let _ = writeln!(err, "cannot serve on port {}: {}", port, e);
            return Ok(1);
        }
    };
    let url = format!("http://127.0.0.1:{}/", port); // not "localhost", which may be another server on ::1
    println!("Serving {} at {}  (this machine only; Ctrl-C to stop)", file_name(&path), url);
    let _ = std::io::stdout().flush();
    if open_browser {
        let opener = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
        let _ = std::process::Command::new(opener).arg(&url).spawn();
    }
    Handler::new(&path, &token, port).run(listener);
    Ok(0)
}
