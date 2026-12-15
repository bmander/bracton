//! bracton: the views of the system.

use crate::date::Date;
use crate::engine::{show_key, Args, Cell, Model, Suppose};
use crate::lang::{self, LangError};
use crate::names::normal;
use crate::proof::{compare_models, decisions_in, describe_answer, describe_event, evidence_in, render_with_rules,
                   unmet, verify, Divergence, Of};
use crate::values::{show, show_opt, Qty, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub fn amount(v: &Value) -> String {
    if v.is_unknown() { "?".into() } else { show(v) }
}

pub fn headline(model: &Model, key: &[Value], cell: &Cell) -> String {
    let what = format!("{}, {}", show(&key[2]), show(&key[3]));
    match model.winner(cell) {
        None => format!("{} owes {} ? for {}: undecided", show(&key[0]), show(&key[1]), what),
        Some(i) => {
            let inst = &model.insts[i];
            format!("{} owes {} {} for {}, due {}", show(&key[0]), show(&key[1]), show_opt(inst.value.as_ref()), what,
                show_opt(inst.due.as_ref()))
        }
    }
}

pub fn obligation_text(key: &[Value]) -> String {
    format!("{} owes {} for {}, {}", show(&key[0]), show(&key[1]), show(&key[2]), show(&key[3]))
}

pub fn wanted(model: &Model, about: &[String]) -> Vec<(Args, Cell)> {
    model.obligations().into_iter().filter(|(key, _)| {
        about.iter().all(|a| {
            let a = normal(a.strip_prefix(':').unwrap_or(a));
            key.iter().any(|part| a == show(part))
        })
    }).collect()
}

/// What is left of an obligation: None if nothing says, Unknown if undecided.
pub fn outstanding(model: &mut Model, key: &[Value]) -> Option<Value> {
    let cell = model.cell("outstanding", key)?;
    if cell.holding.is_empty() {
        return None;
    }
    Some(match model.winner(&cell) {
        Some(w) => model.insts[w].value.clone().unwrap(),
        None => Value::Unknown,
    })
}

fn print_warnings(model: &Model, out: &mut dyn Write) {
    for w in &model.warnings {
        let _ = writeln!(out, "warning: {}", w);
    }
}

/// The obligations that come out differently with each answer to a judgment.
pub fn what_if(model: &Model, pred: &str, args: &[Value]) -> Vec<String> {
    let program = model.program.clone();
    let decl = &program.judgments[pred];
    if decl.asks_value() {
        let mut turns: Vec<String> = vec![];
        for (k, c) in model.obligations() {
            if model.undecided(&c) && model.cell_issues(&c).iter().any(|i| &*i.pred == pred && i.args == args) {
                let t = obligation_text(&k);
                if !turns.contains(&t) {
                    turns.push(t);
                }
            }
        }
        turns.sort();
        let what = decl.value_type.as_ref().map(|t| t.describe()).unwrap_or_else(|| "a value".into());
        if turns.is_empty() {
            return vec![format!("answered with {}", what)];
        }
        return turns.into_iter().map(|t| format!("answered with {}; on it turns: {}", what, t)).collect();
    }
    let mut by_answer: Vec<Vec<(Args, String)>> = vec![];
    for answer in [true, false] {
        let mut suppose = model.suppose.clone();
        suppose.insert((pred.into(), args.to_vec()), Value::Bool(answer));
        let m = Model::new(program.clone(), model.as_of, suppose);
        by_answer.push(m.obligations().into_iter().map(|(k, c)| {
            let text = match m.winner(&c) {
                Some(w) => amount(m.insts[w].value.as_ref().unwrap()),
                None => "undecided".into(),
            };
            (k, text)
        }).collect());
    }
    let mut keys: Vec<Args> = vec![];
    for k in by_answer[0].iter().chain(&by_answer[1]).map(|(k, _)| k) {
        if !keys.contains(k) {
            keys.push(k.clone());
        }
    }
    keys.sort_by_cached_key(|k| k.iter().map(show).collect::<Vec<_>>());
    let get = |i: usize, key: &Args| by_answer[i].iter().find(|(k, _)| k == key).map(|(_, t)| t.clone())
        .unwrap_or_else(|| "nothing".into());
    let mut lines = vec![];
    for key in keys {
        let (yes, no) = (get(0, &key), get(1, &key));
        if yes != no {
            lines.push(format!("{}:  if yes {}, if no {}", obligation_text(&key), yes, no));
        }
    }
    lines
}

fn load(path: &str) -> Result<Rc<lang::Program>, LangError> {
    Ok(Rc::new(lang::load(Path::new(path), None)?))
}

pub struct Options {
    pub about: Vec<String>,
    pub as_of: Option<Date>,
    pub links: bool,
}

// ---------------------------------------------------------------- commands

/// The obligations, and what is left of each.
fn cmd_state(file: &str, o: &Options, out: &mut dyn Write) -> Result<i32, LangError> {
    let mut model = Model::new(load(file)?, o.as_of, Suppose::new());
    print_warnings(&model, out);
    for (key, cell) in wanted(&model, &o.about) {
        let left = outstanding(&mut model, &key);
        let mut tail = String::new();
        if let (Some(winner), Some(left)) = (model.winner(&cell), left) {
            match &left {
                Value::Unknown => tail = "; what is left is undecided".into(),
                _ => {
                    let (amount, units) = match &left {
                        Value::Qty(q) => (q.amount.clone(), Some(q.units.clone())),
                        Value::Num(n) => (n.clone(), None),
                        Value::Bool(b) => (crate::num::Num::int(*b as i64), None),
                        other => panic!("not an amount: {}", show(other)),
                    };
                    if amount.signum() < 0 {
                        let over = match units {
                            Some(u) => Value::Qty(Qty::new(amount.neg(), u)),
                            None => Value::Num(amount.neg()),
                        };
                        tail = format!("; overpaid by {}", show(&over));
                    } else if amount.is_zero() {
                        tail = "; discharged".into();
                    } else {
                        tail = format!("; {} outstanding", show(&left));
                        if let Some(as_of) = o.as_of {
                            let due = model.insts[winner].due.clone();
                            if let Some(Value::Date(d)) = due {
                                if d < as_of {
                                    tail += &format!(", overdue on {}", as_of);
                                }
                            }
                        }
                    }
                }
            }
            let contested = decisions_in(&mut model, winner).iter()
                .any(|d| model.contested.contains_key(&(d.pred.clone(), d.args.clone())));
            if contested {
                tail += "; contested";
            }
        }
        let _ = writeln!(out, "{}{}", headline(&model, &key, &cell), tail);
        let mut issues: Vec<_> = model.cell_issues(&cell).into_iter().collect();
        issues.sort_by(|a, b| a.text.cmp(&b.text));
        for issue in issues {
            let _ = writeln!(out, "    {}: {}", issue.kind, issue.text);
        }
    }
    Ok(0)
}

fn print_proof(model: &mut Model, of: Of, pad: &str, links: bool, out: &mut dyn Write) {
    let program = model.program.clone();
    for (line, rule) in render_with_rules(model, of) {
        let _ = writeln!(out, "{}{}", pad, line);
        if let (true, Some(rule)) = (links, rule) {
            let indent = line.chars().count() - crate::text::lstrip(&line).chars().count();
            for url in rule.cited(&program).links(&program) {
                let _ = writeln!(out, "{}{}  {}", pad, " ".repeat(indent), url);
            }
        }
    }
}

/// Each obligation with its proof.
fn cmd_explain(file: &str, o: &Options, out: &mut dyn Write) -> Result<i32, LangError> {
    let mut model = Model::new(load(file)?, o.as_of, Suppose::new());
    print_warnings(&model, out);
    let mut first = true;
    for (key, cell) in wanted(&model, &o.about) {
        if !first {
            let _ = writeln!(out);
        }
        first = false;
        let _ = writeln!(out, "{}", headline(&model, &key, &cell));
        for &inst in &cell.holding {
            print_proof(&mut model, Of::Inst(inst), "  ", o.links, out);
        }
        let mut issues: Vec<_> = model.cell_issues(&cell).into_iter().collect();
        issues.sort_by(|a, b| a.text.cmp(&b.text));
        for issue in issues {
            let _ = writeln!(out, "  {}: {}", issue.kind, issue.text);
            let violations = model.violations.clone();
            for v in &violations {
                if *v.issue == *issue {
                    print_proof(&mut model, Of::Violation(v), "    ", o.links, out);
                }
            }
        }
    }
    Ok(0)
}

/// The questions only a person can answer, and what turns on each.
fn cmd_ask(file: &str, o: &Options, out: &mut dyn Write) -> Result<i32, LangError> {
    let model = Model::new(load(file)?, o.as_of, Suppose::new());
    print_warnings(&model, out);
    let program = model.program.clone();
    let issues = model.open_issues();
    for issue in &issues {
        let _ = writeln!(out, "{}: {}", issue.kind, issue.text);
        if issue.kind == "judgment" {
            let decl = &program.judgments[&issue.pred];
            for (label, pattern) in [("to be answered by", &decl.answered_by), ("open to challenge by", &decl.open_to),
                                     ("settled by", &decl.settled_by)] {
                let _ = writeln!(out, "    {} {}", label, show_opt(Model::resolve_party(pattern, decl, &issue.args).as_ref()));
            }
            for line in what_if(&model, &issue.pred, &issue.args) {
                let _ = writeln!(out, "    {}", line);
            }
        }
    }
    for (key, challenges) in &model.contested {
        let _ = writeln!(out, "contested: {}", model.question(&key.0, &key.1));
        let a = &program.answers[model.answers[key]];
        let _ = writeln!(out, "    answered {} by {} for {}: {}", show(&a.answer), show(&a.by), show(&a.for_), a.because);
        for &c in challenges {
            let c = &program.challenges[c];
            let _ = writeln!(out, "    challenged by {}, {}: {}", show(&c.by), c.on, c.because);
        }
        for line in what_if(&model, &key.0, &key.1) {
            let _ = writeln!(out, "    {}", line);
        }
    }
    let mut moot: Vec<_> = model.asked.iter().filter(|i| !issues.contains(i)).collect();
    moot.sort_by(|a, b| a.text.cmp(&b.text));
    for issue in moot {
        let _ = writeln!(out, "not needed: {}", issue.text);
        let _ = writeln!(out, "    nothing owed turns on the answer");
    }
    if issues.is_empty() && model.contested.is_empty() {
        let _ = writeln!(out, "Nothing is waiting on an answer.");
    }
    Ok(0)
}

/// Two ledgers: what each derives, and the step at which they part.
fn cmd_reconcile(ours: &str, theirs: &str, o: &Options, out: &mut dyn Write) -> Result<i32, LangError> {
    let mut a_model = Model::new(load(ours)?, o.as_of, Suppose::new());
    let mut b_model = Model::new(load(theirs)?, o.as_of, Suppose::new());
    let names = (a_model.program.main().name.clone(), b_model.program.main().name.clone());
    let mut keys: Vec<Args> = vec![];
    for m in [&a_model, &b_model] {
        for (k, _) in wanted(m, &o.about) {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    let mut differences = 0;
    let mut told: Vec<Divergence> = vec![];
    for key in keys {
        let state = |m: &mut Model| match m.cell("owes", &key) {
            Some(c) if !c.holding.is_empty() => match m.winner(&c) {
                Some(w) => amount(m.insts[w].value.as_ref().unwrap()),
                None => "undecided".into(),
            },
            _ => "nothing".into(),
        };
        let va = state(&mut a_model);
        let vb = state(&mut b_model);
        let title = obligation_text(&key);
        if va == vb {
            let _ = writeln!(out, "{}: {}, agreed", title, va);
            continue;
        }
        differences += 1;
        let _ = writeln!(out, "{}: {} has {}, {} has {}", title, names.0, va, names.1, vb);
        for d in compare_models(&mut a_model, &mut b_model, "owes", &key) {
            if told.contains(&d) {
                let _ = writeln!(out, "    the same {}: {}", d.kind, d.what);
                continue;
            }
            let _ = writeln!(out, "    they part on a {}: {}", d.kind, d.what);
            let _ = writeln!(out, "        {}: {}", names.0, d.ours);
            let _ = writeln!(out, "        {}: {}", names.1, d.theirs);
            told.push(d);
        }
    }
    Ok(if differences > 0 { 1 } else { 0 })
}

/// Check every proof, and say how each fact and judgment under it is attested.
fn cmd_audit(file: &str, o: &Options, out: &mut dyn Write) -> Result<i32, LangError> {
    let mut model = Model::new(load(file)?, o.as_of, Suppose::new());
    print_warnings(&model, out);
    let mut bad = 0;
    for (key, cell) in wanted(&model, &o.about) {
        let _ = writeln!(out, "{}", headline(&model, &key, &cell));
        let Some(winner) = model.winner(&cell) else {
            let _ = writeln!(out, "    no proof: undecided");
            for issue in model.cell_issues(&cell) {
                let _ = writeln!(out, "    {}: {}", issue.kind, issue.text);
            }
            continue;
        };
        match verify(&mut model, winner) {
            Ok(()) => {
                let _ = writeln!(out, "    proof checked");
            }
            Err(e) => {
                bad += 1;
                let _ = writeln!(out, "    PROOF FAILS: {}", e);
            }
        }
        let evidence = evidence_in(&model, winner);
        for fact in evidence.facts {
            let inst = &model.insts[fact];
            let event = inst.event.as_ref().unwrap();
            let mut attesters: Vec<&Value> = vec![];
            for (w, _) in &event.attested {
                if !attesters.contains(&w) {
                    attesters.push(w);
                }
            }
            let mark = if attesters.len() < 2 { "one side only".to_string() } else { format!("{} parties", attesters.len()) };
            let _ = writeln!(out, "    {:13}  {}    [{}]", mark, inst, describe_event(event));
        }
        for line in evidence.absences {
            let _ = writeln!(out, "    absence        {}", line);
        }
        for d in decisions_in(&mut model, winner) {
            let _ = writeln!(out, "    judgment       {}?  {}", show_key(&d.pred, &d.args, None),
                describe_answer(&model, &d.pred, &d.args, d.answer));
        }
    }
    Ok(if bad > 0 { 1 } else { 0 })
}

/// The case's title, and what is wrong with how it came out: nothing, it is hoped.
pub fn run_case(path: &Path) -> Result<(String, Vec<String>), LangError> {
    let program = Rc::new(lang::load(path, None)?);
    let mut model = Model::plain(program);
    let mut wrong: Vec<String> = model.warnings.iter().map(|w| w.to_string()).collect();
    wrong.extend(unmet(&mut model).into_iter().map(|(_, text)| text));
    Ok((model.program.main().title.clone(), wrong))
}

fn brac_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            brac_files(&p, out);
        } else if p.extension().map(|e| e == "brac").unwrap_or(false) {
            out.push(p);
        }
    }
}

/// Every .brac file below a directory, in the order of their paths (each directory's entries are
/// taken in order, so they come so).
pub fn rglob(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    brac_files(dir, &mut out);
    out
}

/// Each cite of some rules files, a directory's among them, against the text the project keeps of
/// the place it names. Refused where a cite names a subdivision the section does not have, or a
/// section whose text is not kept; what else does not bear a cite out is counted and listed.
fn cmd_check(files: &[String], out: &mut dyn Write) -> Result<i32, LangError> {
    use crate::cite::Found;
    use std::collections::BTreeMap;
    let mut paths = vec![];
    for f in files {
        let p = Path::new(f);
        if p.is_dir() { paths.extend(rglob(p)) } else { paths.push(p.to_path_buf()) }
    }
    let mut counts: BTreeMap<Found, usize> = BTreeMap::new();
    let mut said: Vec<(Found, String)> = vec![];
    let mut glosses: Vec<String> = vec![];
    for path in &paths {
        let blocks = lang::read_blocks(path, None)?;
        if !blocks.first().map(|b| ["public", "contract"].contains(&lang::word(&b[0].text))).unwrap_or(false) {
            continue;
        }
        let program = lang::load(path, None)?;
        for (d, c) in program.glosses_citing() {
            glosses.push(format!("{}: the gloss cites {}: write it as cites", d.where_, c));
        }
        let program = program.check_cites().into_iter().map(|(c, f, text)| (f, format!("{}: {}", c.where_, text)));
        for (f, text) in program {
            *counts.entry(f.clone()).or_default() += 1;
            if !matches!(f, Found::Bears | Found::Unchecked) {
                said.push((f, text));
            }
        }
    }
    said.sort();
    for text in said.iter().map(|(_, t)| t).chain(&glosses) {
        let _ = writeln!(out, "{}", text);
    }
    let total: usize = counts.values().sum();
    let _ = writeln!(out, "{} cites in {} files:", total, paths.len());
    for (f, n) in &counts {
        let _ = writeln!(out, "  {:6} {}", n, f.describe());
    }
    if !glosses.is_empty() {
        // counted, not refused: the gloss's words still say where, only not as a link
        let _ = writeln!(out, "{} glosses end with a citation that a cites line would make a link", glosses.len());
    }
    let refused = counts.keys().any(|f| matches!(f, Found::NoSubdivision | Found::NoSection));
    Ok(if refused { 1 } else { 0 })
}

/// Run settled cases and compare.
fn cmd_cases(files: &[String], jobs: usize, out: &mut dyn Write) -> Result<i32, LangError> {
    let mut paths = vec![];
    for f in files {
        let p = Path::new(f);
        if p.is_dir() {
            paths.extend(rglob(p));
        } else {
            paths.push(p.to_path_buf());
        }
    }
    let mut cases = vec![];
    for p in paths {
        let blocks = lang::read_blocks(&p, None)?;
        if blocks.first().map(|b| lang::word(&b[0].text) == "case").unwrap_or(false) {
            cases.push(p);
        }
    }
    let (mut ran, mut failed) = (0, 0);
    let mut refused = None;
    let run = |case: &PathBuf| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_case(case)))
            .unwrap_or_else(|p| Err(LangError::plain(p.downcast_ref::<String>().cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())))
            .map_err(|e| e.to_string())
    };
    crate::threads::in_order(&cases, jobs, run, |i, result| {
        let (title, wrong) = match result {
            Ok(r) => r,
            Err(e) => {
                refused = Some(e);
                return false;
            }
        };
        ran += 1;
        if !wrong.is_empty() {
            failed += 1;
        }
        let stem = cases[i].file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let _ = writeln!(out, "{:8} {}: {}", if wrong.is_empty() { "agrees " } else { "DIFFERS" }, stem, title);
        for w in &wrong {
            let _ = writeln!(out, "    {}", w);
        }
        let _ = out.flush();
        true
    });
    if let Some(e) = refused {
        return Err(LangError::plain(e));
    }
    let _ = writeln!(out, "{} of {} settled cases come out as they were settled", ran - failed, ran);
    Ok(if failed > 0 || ran == 0 { 1 } else { 0 })
}

// ---------------------------------------------------------------- arguments

const USAGE: &str = "usage: bracton [-h] {state,explain,ask,audit,reconcile,cases,check,lsp,serve} ...";

const HELP: &str = "usage: bracton [-h] {state,explain,ask,audit,reconcile,cases,check,lsp,serve} ...

Who owes whom what, and why.

positional arguments:
  {state,explain,ask,audit,reconcile,cases,check,lsp,serve}
    state               The obligations, and what is left of each.
    explain             Each obligation with its proof.
    ask                 The questions only a person can answer, and what turns
                        on each.
    audit               Check every proof, and say how each fact and judgment
                        under it is attested.
    reconcile           Two ledgers: what each derives, and the step at which
                        they part.
    cases               Run settled cases and compare.
    check               Each cite of rules files against the text of the
                        place it names, as documents/ keeps it.
    lsp                 Serve an editor: the Language Server Protocol, on
                        standard input and output.
    serve               An interface in the browser, built from the
                        declarations: what is owed and why, the open
                        questions, and forms that record events and answers in
                        the ledger.

options:
  -h, --help            show this help message and exit
";

fn usage_of(command: &str) -> String {
    match command {
        "state" | "explain" | "ask" | "audit" => format!("usage: bracton {} [-h]{} [--about WORD] [--as-of DATE] file",
            command, if command == "explain" { " [--links]" } else { "" }),
        "reconcile" => "usage: bracton reconcile [-h] [--about WORD] [--as-of DATE] ours theirs".into(),
        "cases" => "usage: bracton cases [-h] [--jobs JOBS] files [files ...]".into(),
        "check" => "usage: bracton check [-h] files [files ...]".into(),
        "lsp" => "usage: bracton lsp [-h]".into(),
        "serve" => "usage: bracton serve [-h] [--port PORT] [--open] file".into(),
        _ => USAGE.into(),
    }
}

/// What the command line asks for.
pub enum Command {
    State(String, Options),
    Explain(String, Options),
    Ask(String, Options),
    Audit(String, Options),
    Reconcile(String, String, Options),
    Cases(Vec<String>, usize),
    Check(Vec<String>),
    Lsp,
    Serve(String, u16, bool),
}

/// The command a command line asks for; or the exit code and what to say on standard error.
pub fn parse(argv: &[String]) -> Result<Command, (i32, String, bool)> {
    let fail = |usage: &str, text: String| Err((2, format!("{}\nbracton: error: {}\n", usage, text), false));
    let Some(command) = argv.first() else {
        return fail(USAGE, "the following arguments are required: command".into());
    };
    if command == "-h" || command == "--help" {
        return Err((0, HELP.into(), true));
    }
    let known = ["state", "explain", "ask", "audit", "reconcile", "cases", "check", "lsp", "serve"];
    if !known.contains(&command.as_str()) {
        return fail(USAGE, format!("argument command: invalid choice: {} (choose from {})", crate::text::repr(command),
            known.iter().map(|k| crate::text::repr(k)).collect::<Vec<_>>().join(", ")));
    }
    let usage = usage_of(command);
    let fail = |text: String| Err((2, format!("{}\nbracton {}: error: {}\n", usage, command, text), false));
    let mut positional: Vec<String> = vec![];
    let mut about = vec![];
    let mut as_of = None;
    let mut links = false;
    let mut jobs = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let mut port: u16 = 8765;
    let mut open = false;
    let has_about = ["state", "explain", "ask", "audit", "reconcile"].contains(&command.as_str());
    let mut i = 1;
    let mut only_positional = false;
    while i < argv.len() {
        let a = &argv[i];
        i += 1;
        if only_positional || !a.starts_with('-') || a == "-" {
            positional.push(a.clone());
            continue;
        }
        if a == "--" {
            only_positional = true;
            continue;
        }
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f.to_string(), Some(v.to_string())),
            _ => (a.clone(), None),
        };
        let mut value = |name: &str| -> Result<String, (i32, String, bool)> {
            if let Some(v) = &inline {
                return Ok(v.clone());
            }
            if i < argv.len() && !argv[i].starts_with('-') {
                i += 1;
                return Ok(argv[i - 1].clone());
            }
            Err((2, format!("{}\nbracton {}: error: argument {}: expected one argument\n", usage, command, name), false))
        };
        match flag.as_str() {
            "-h" | "--help" => return Err((0, format!("{}\n", usage), true)),
            "--about" if has_about => about.push(value("--about")?),
            "--as-of" if has_about => {
                let v = value("--as-of")?;
                match Date::parse(&v) {
                    Ok(d) => as_of = Some(d),
                    Err(_) => return fail(format!("argument --as-of: invalid fromisoformat value: {}", crate::text::repr(&v))),
                }
            }
            "--links" if command == "explain" => links = true,
            "--jobs" | "-j" if command == "cases" => {
                let v = value("--jobs/-j")?;
                match v.parse::<i64>() {
                    Ok(n) => jobs = n.max(1) as usize,
                    Err(_) => return fail(format!("argument --jobs/-j: invalid int value: {}", crate::text::repr(&v))),
                }
            }
            "--port" if command == "serve" => {
                let v = value("--port")?;
                match v.parse::<u16>() {
                    Ok(n) => port = n,
                    Err(_) => return fail(format!("argument --port: invalid int value: {}", crate::text::repr(&v))),
                }
            }
            "--open" if command == "serve" => open = true,
            _ if flag.starts_with("-j") && command == "cases" && flag.len() > 2 => {
                match flag[2..].parse::<i64>() {
                    Ok(n) => jobs = n.max(1) as usize,
                    Err(_) => return fail(format!("argument --jobs/-j: invalid int value: {}", crate::text::repr(&flag[2..]))),
                }
            }
            _ => return Err((2, format!("{}\nbracton: error: unrecognized arguments: {}\n", USAGE, a), false)),
        }
    }
    let options = Options { about, as_of, links };
    let want = |names: &[&str], positional: &[String]| -> Result<(), (i32, String, bool)> {
        if positional.len() < names.len() {
            let missing = names[positional.len()..].join(", ");
            return Err((2, format!("{}\nbracton {}: error: the following arguments are required: {}\n", usage, command, missing), false));
        }
        if positional.len() > names.len() {
            return Err((2, format!("{}\nbracton: error: unrecognized arguments: {}\n", USAGE,
                positional[names.len()..].join(" ")), false));
        }
        Ok(())
    };
    Ok(match command.as_str() {
        "state" | "explain" | "ask" | "audit" => {
            want(&["file"], &positional)?;
            let file = positional.remove(0);
            match command.as_str() {
                "state" => Command::State(file, options),
                "explain" => Command::Explain(file, options),
                "ask" => Command::Ask(file, options),
                _ => Command::Audit(file, options),
            }
        }
        "reconcile" => {
            want(&["ours", "theirs"], &positional)?;
            Command::Reconcile(positional[0].clone(), positional[1].clone(), options)
        }
        "cases" => {
            if positional.is_empty() {
                return Err((2, format!("{}\nbracton cases: error: the following arguments are required: files\n", usage), false));
            }
            Command::Cases(positional, jobs)
        }
        "check" => {
            if positional.is_empty() {
                return Err((2, format!("{}\nbracton check: error: the following arguments are required: files\n", usage), false));
            }
            Command::Check(positional)
        }
        "lsp" => {
            want(&[], &positional)?;
            Command::Lsp
        }
        _ => {
            want(&["file"], &positional)?;
            Command::Serve(positional.remove(0), port, open)
        }
    })
}

/// Run a command line, writing what it says to out and err; the exit code.
pub fn main(argv: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let command = match parse(argv) {
        Ok(c) => c,
        Err((code, text, to_out)) => {
            let _ = if to_out { write!(out, "{}", text) } else { write!(err, "{}", text) };
            return code;
        }
    };
    let result = match command {
        Command::State(f, o) => cmd_state(&f, &o, out),
        Command::Explain(f, o) => cmd_explain(&f, &o, out),
        Command::Ask(f, o) => cmd_ask(&f, &o, out),
        Command::Audit(f, o) => cmd_audit(&f, &o, out),
        Command::Reconcile(a, b, o) => cmd_reconcile(&a, &b, &o, out),
        Command::Cases(files, jobs) => cmd_cases(&files, jobs, out),
        Command::Check(files) => cmd_check(&files, out),
        Command::Lsp => Ok(crate::lsp::run()),
        Command::Serve(file, port, open) => crate::serve::serve(&file, port, open, err),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            let _ = writeln!(err, "error: {}", e);
            2
        }
    }
}
