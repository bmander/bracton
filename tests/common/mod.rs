//! What the tests share: where the repository is, values written briefly, and files of their own.
#![allow(dead_code)]

use bracton::date::Date;
use bracton::engine::{Model, Suppose};
use bracton::lang::{self, LangError, Program};
use bracton::num::Num;
use bracton::values::{money, Value};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn ana() -> PathBuf {
    root().join("examples").join("ana")
}

pub fn date(y: i32, m: u32, d: u32) -> Date {
    Date::ymd(y, m, d)
}

pub fn day(y: i32, m: u32, d: u32) -> Value {
    Value::Date(date(y, m, d))
}

pub fn s(name: &str) -> Value {
    Value::sym(name)
}

pub fn int(n: i64) -> Value {
    Value::int(n)
}

pub fn sym(names: &[&str]) -> Vec<Value> {
    names.iter().map(|n| Value::sym(n)).collect()
}

/// An amount of US dollars, as written in decimal: usd("1470.50").
pub fn usd(text: &str) -> Value {
    money(Num::parse(text).unwrap_or_else(|| panic!("not an amount: {}", text)))
}

pub fn num(text: &str) -> Value {
    Value::Num(Num::parse(text).unwrap())
}

pub fn wages_of(week: Date) -> Vec<Value> {
    let mut k = sym(&["acme", "ana", "wages"]);
    k.push(Value::Date(week));
    k
}

pub fn wages() -> Vec<Value> {
    wages_of(date(2026, 11, 2))
}

/// Run a test with room for the interpreter, which recurses as deep as the rules do.
#[allow(unused_imports)] // not every test needs it
pub use bracton::threads::deep;

pub fn load(path: &Path) -> Rc<Program> {
    Rc::new(lang::load(path, None).unwrap_or_else(|e| panic!("{}", e)))
}

pub fn model_of(path: &Path) -> Model {
    Model::new(load(path), None, Suppose::new())
}

/// What holds for pred(args).
#[derive(Clone, Debug, PartialEq)]
pub enum Holds {
    Nothing,
    Undecided,
    Value(Value),
}

pub fn value(m: &mut Model, pred: &str, args: &[Value]) -> Holds {
    match m.cell_or_otherwise(pred, args) {
        None => Holds::Nothing,
        Some(c) if c.holding.is_empty() => Holds::Nothing,
        Some(c) => match m.winner(&c) {
            Some(w) => Holds::Value(m.insts[w].value.clone().unwrap()),
            None => Holds::Undecided,
        },
    }
}

/// The value of the winner of pred(args), which must be decided.
pub fn winner_value(m: &mut Model, pred: &str, args: &[Value]) -> Value {
    match value(m, pred, args) {
        Holds::Value(v) => v,
        other => panic!("{}{:?}: {:?}", pred, args, other),
    }
}

/// The error says what the pattern matches.
pub fn matches(e: &LangError, saying: &str) {
    assert!(regex::Regex::new(saying).unwrap().is_match(&e.to_string()), "{:?} does not say {:?}", e.to_string(), saying);
}

static COUNT: AtomicUsize = AtomicUsize::new(0);

/// A directory of a test's own, removed when the test is done.
pub struct Files {
    pub dir: PathBuf,
}

impl Default for Files {
    fn default() -> Self {
        Files::new()
    }
}

impl Files {
    pub fn new() -> Files {
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("bracton-test-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // the loader resolves paths, so the directory is named as it resolves
        let dir = std::fs::canonicalize(&dir).unwrap();
        Files { dir }
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, text).unwrap();
        path
    }

    /// Rules in a public file, and a ledger that uses them.
    pub fn program(&self, rules: &str, events: &str) -> Result<Rc<Program>, LangError> {
        self.write("rules.brac", &format!("public law\n{}", rules));
        let path = self.write("ledger.brac", &format!("ledger books\nuse \"rules.brac\"\n{}", events));
        lang::load(&path, None).map(Rc::new)
    }

    pub fn model(&self, rules: &str, events: &str, as_of: Option<Date>) -> Model {
        let program = self.program(rules, events).unwrap_or_else(|e| panic!("{}", e));
        Model::new(program, as_of, Suppose::new())
    }

    /// The rules are refused, with an error matching the pattern.
    pub fn refuses(&self, rules: &str, saying: &str) {
        match self.program(rules, "") {
            Ok(_) => panic!("not refused, expected {:?}:\n{}", saying, rules),
            Err(e) => matches(&e, saying),
        }
    }

    /// The rules and events are refused, with an error matching the pattern.
    pub fn refused(&self, rules: &str, events: &str, saying: &str) {
        match self.program(rules, events) {
            Ok(_) => panic!("not refused, expected {:?}", saying),
            Err(e) => matches(&e, saying),
        }
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
