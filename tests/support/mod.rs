//! What the tests of the encoded law share, beyond tests/common: running many case files at once,
//! what a cell comes to as text, rounding, and the published tables they are checked against.
#![allow(dead_code)]

use bracton::engine::{Cell, Model};
use bracton::lang::{self, Tokens};
use bracton::num::Num;
use bracton::proof::verify;
use bracton::values::{py_str, Value};
use bracton::where_::Where;
use num_bigint::BigInt;
use num_integer::Integer;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Each item worked on by one of a few threads, each with room for the interpreter; in order.
pub fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(items.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
    let done = std::sync::Mutex::new(&mut out);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let (next, done, f) = (&next, &done, &f);
            std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(scope, move || loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if i >= items.len() {
                    break;
                }
                let r = f(&items[i]);
                done.lock().unwrap()[i] = Some(r);
            }).unwrap();
        }
    });
    out.into_iter().map(|r| r.unwrap()).collect()
}

/// The .brac files directly in a directory, in the order of their names.
pub fn brac_files(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().map(|e| e == "brac").unwrap_or(false)).collect();
    paths.sort();
    paths
}

pub fn stem(path: &Path) -> String {
    path.file_stem().unwrap().to_string_lossy().to_string()
}

/// What is wrong with how a settled case came out: nothing, it is hoped.
pub fn run_case(path: &Path) -> Vec<String> {
    match bracton::cli::run_case(path) {
        Ok((_, wrong)) => wrong,
        Err(e) => panic!("{}: {}", path.display(), e),
    }
}

/// The cases that do not come out as they say, by name, with what is wrong with each.
pub fn failing(paths: &[PathBuf]) -> BTreeMap<String, Vec<String>> {
    let wrong = parallel(paths, |p| run_case(p));
    paths.iter().zip(wrong).filter(|(_, w)| !w.is_empty()).map(|(p, w)| (stem(p), w)).collect()
}

pub fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// What a cell comes to: nothing; undecided, on issues of these kinds; or a value, as text.
#[derive(Clone, Debug, PartialEq)]
pub enum Got {
    Nothing,
    On(BTreeSet<String>),
    Is(String),
}

pub fn is(text: &str) -> Got {
    Got::Is(text.to_string())
}

pub fn on(kinds: &[&str]) -> Got {
    Got::On(kinds.iter().map(|k| k.to_string()).collect())
}

/// The cell's winner checked by its proof, and its value written as `show` writes it (or as
/// `str` does in Python, with `plain`).
pub fn got(m: &mut Model, cell: Option<Cell>, plain: bool) -> Got {
    let Some(cell) = cell.filter(|c| !c.holding.is_empty()) else { return Got::Nothing };
    match m.winner(&cell) {
        None => Got::On(m.cell_issues(&cell).iter().map(|i| i.kind.to_string()).collect()),
        Some(w) => {
            verify(m, w).unwrap_or_else(|e| panic!("{}", e));
            let v = m.insts[w].value.clone().unwrap();
            Got::Is(if plain { py_str(&v) } else { bracton::values::show(&v) })
        }
    }
}

/// What is concluded for p(args), the arguments written as they are shown: the first cell whose
/// arguments show so, with anything holding.
pub fn shown(m: &mut Model, text: &str) -> Got {
    let (pred, rest) = text.split_once('(').unwrap();
    let args: Vec<String> = rest.trim_end_matches(')').split(',').map(|a| a.trim().to_string()).collect();
    let found = m.cells(pred).and_then(|t| t.iter().find(|(k, c)| {
        k.iter().map(bracton::values::show).collect::<Vec<_>>() == args && !c.holding.is_empty()
    }).map(|(_, c)| c.clone()));
    match found {
        None => Got::Nothing,
        some => got(m, some, false),
    }
}

/// A value written as the language writes it: acme, $40, 2026-03-02.
pub fn ground(text: &str) -> Value {
    let place = Where::words("t");
    let mut t = Tokens::new(text, &place, true).unwrap();
    lang::ground_term(&lang::parse_factor(&mut t).unwrap(), &place).unwrap()
}

/// To the nearest whole number, a half up.
pub fn round_half_up(x: &Num) -> BigInt {
    let twice = x.mul(&Num::int(2)).add(&Num::int(1));
    twice.floor().div_floor(&BigInt::from(2))
}

/// The rows of a table of comma-separated values, by the names in its first line.
pub fn read_rows(path: &Path) -> Vec<HashMap<String, String>> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text.lines();
    let header: Vec<String> = lines.next().unwrap().split(',').map(String::from).collect();
    lines.filter(|l| !l.is_empty()).map(|l| {
        let cells: Vec<&str> = l.split(',').collect();
        assert_eq!(cells.len(), header.len(), "{}", l);
        header.iter().cloned().zip(cells.into_iter().map(String::from)).collect()
    }).collect()
}

/// A decimal number as written in a table: 1.5, 200.
pub fn decimal(text: &str) -> Num {
    Num::parse(text).unwrap_or_else(|| panic!("not a number: {}", text))
}

/// The day the withholding tests pay on.
pub fn pay_day() -> bracton::date::Date {
    bracton::date::Date::ymd(2026, 3, 6)
}

/// An event of 1 January 2026, attested by the worker if the second argument is one and `by` is
/// "w", else by the firm.
pub fn event(pred: &str, args: Vec<Value>, value: Value, by: &str) -> lang::Event {
    let who = if by == "w" && args.len() > 1 && matches!(args[1], Value::Sym(_)) {
        args[1].clone()
    } else {
        Value::sym("firm")
    };
    lang::Event {
        atom: lang::Atom::valued(pred.into(), args.into_iter().map(lang::Expr::Lit).collect(), lang::Expr::Lit(value)),
        on: Some(bracton::date::Date::ymd(2026, 1, 1)),
        attested: vec![(who, String::new())],
        where_: Where::words("test"),
        because: None,
    }
}

/// An event that is so, of the worker's.
pub fn fact(pred: &str, args: Vec<Value>) -> lang::Event {
    event(pred, args, Value::Bool(true), "w")
}
