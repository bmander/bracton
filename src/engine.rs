//! Derivation: from facts and rules to conclusions, each with the reasons for it.
//!
//! Every predicate is worked out once, after the predicates it rests on. For each key (a
//! predicate and its arguments) all the rules that speak about it are collected; those that a
//! prevailing rule takes out are removed; what is left is the conclusion.
//!
//! There are three outcomes, not two. A conclusion may hold, not hold, or be *undecided*, because
//! it turns on a judgment nobody has made, a fact the parties dispute, two rules that conflict
//! with neither prevailing, or premises the law says cannot all be so. The engine never guesses
//! at an undecided matter; it carries the open issue forward to whatever depends on it. An issue
//! that cannot make a difference, because some other rule settles the matter, is dropped on the
//! way.

use crate::date::Date;
use crate::lang::*;
use crate::types::mismatch;
use crate::values::{arith, call, compare, show, Tri, Value, ValueProblem};
use crate::where_::Said;
use indexmap::IndexMap;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::rc::Rc;

pub type Args = Rc<[Value]>;
pub type InstId = usize;
pub type Issues = BTreeSet<Rc<Issue>>;
pub type Key = (Rc<str>, Args);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    In,
    Out,
    Undecided,
    Defeated,
}

impl Status {
    pub fn name(&self) -> &'static str {
        match self {
            Status::In => "in",
            Status::Out => "out",
            Status::Undecided => "undecided",
            Status::Defeated => "defeated",
        }
    }
}

pub use Status::{Defeated as DEFEATED, In as IN, Out as OUT, Undecided as UNDECIDED};

pub fn show_args(args: &[Value]) -> String {
    args.iter().map(show).collect::<Vec<_>>().join(", ")
}

/// p(a, b), or p(a, b) = v where there is a value other than yes.
pub fn show_key(pred: &str, args: &[Value], value: Option<&Value>) -> String {
    let text = format!("{}({})", pred, show_args(args));
    match value {
        None | Some(Value::Bool(true)) => text,
        Some(Value::Unknown) => format!("{} = ?", text),
        Some(v) => format!("{} = {}", text, show(v)),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Issue {
    pub kind: &'static str, // judgment | disputed | conflict | inconsistent | gap | missing | error
    pub pred: Rc<str>,
    pub args: Vec<Value>,
    pub text: String,
}

impl Issue {
    pub fn new(kind: &'static str, pred: &str, args: &[Value], text: String) -> Rc<Issue> {
        Rc::new(Issue { kind, pred: pred.into(), args: args.to_vec(), text })
    }
}

/// Why a negative premise can (or cannot yet) be established.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Absence {
    Open,
    Closed,
    Denied(usize), // program.denials
    Stated(InstId), // a different value, including an explicit "no"
    Default(Value),
    Derived, // no matching conclusion, or a predicate suspended in this scope
}

/// What a step of a proof rests on.
#[derive(Clone, Debug)]
pub enum Ground {
    Read(InstId),
    /// Instance numbers inside this ground belong to the corresponding child model.
    Scoped { context: Rc<Context>, premises: Vec<Ground> },
    Absent { pred: Rc<str>, pattern: Vec<Option<Value>>, where_: String, basis: Absence },
    Decision { pred: Rc<str>, args: Args, wanted: bool, answer: Option<usize> },
    Test(String),
    Unstated { pred: Rc<str>, args: Args },
    /// A table with no row for the key, where its law is not encoded.
    Missing { pred: Rc<str>, args: Args },
    /// Nothing stated or concluded for the key: the value its declaration takes otherwise.
    Otherwise { pred: Rc<str>, args: Args, value: Value },
    /// An aggregate; for a marginal one, each part of the amount and the tax on it, in words.
    Total { pred: Rc<str>, insts: Vec<InstId>, value: Option<Value>, kind: &'static str, parts: Vec<String>,
            completion: Option<usize> },
}

/// One rule (or one attested event) speaking about one key.
#[derive(Clone, Debug)]
pub struct Instance {
    pub pred: Rc<str>,
    pub args: Args,
    pub value: Option<Value>, // None if the rule only takes another out of play
    pub rule: Option<usize>,
    pub status: Status,
    pub premises: Vec<Ground>,
    pub issues: Issues,
    pub reason: String, // why it is out
    pub env: Env,
    pub due: Option<Value>,
    pub event: Option<Rc<Event>>,
    pub defeated_by: Option<InstId>,
    pub final_: Option<Status>,
    pub given: bool,
}

impl fmt::Display for Instance {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&show_key(&self.pred, &self.args, self.value.as_ref()))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub instances: Vec<InstId>,
    pub holding: Vec<InstId>, // IN or UNDECIDED, with a value
}

/// Premises that a contradiction says cannot all be so, and that are; or that may be.
#[derive(Clone, Debug)]
pub struct Violation {
    pub contradiction: usize,
    pub premises: Vec<Ground>,
    pub issue: Rc<Issue>,
    pub issues: Issues, // what each premise is left undecided on: the issue, and those it turns on
}

impl Violation {
    pub fn certain(&self) -> bool {
        self.issues.len() == 1 && self.issues.contains(&self.issue)
    }

    /// What it reads, each of which it leaves undecided.
    pub fn read(&self) -> Vec<InstId> {
        reads(&self.premises)
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.issue.text)
    }
}

/// The instances some premises read, each once.
pub fn reads(premises: &[Ground]) -> Vec<InstId> {
    let mut out: Vec<InstId> = vec![];
    for p in premises {
        if let Ground::Read(i) | Ground::Absent { basis: Absence::Stated(i), .. } = p {
            if !out.contains(i) {
                out.push(*i);
            }
        }
    }
    for p in premises {
        if let Ground::Total { insts, .. } = p {
            for i in insts {
                if !out.contains(i) {
                    out.push(*i);
                }
            }
        }
    }
    out
}

/// Names and their values, in the order they were given.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Env(pub Vec<(Rc<str>, Value)>);

impl Env {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|(n, _)| &**n == name).map(|(_, v)| v)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.0.iter().any(|(n, _)| &**n == name)
    }

    pub fn insert(&mut self, name: &Rc<str>, value: Value) {
        match self.0.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = value,
            None => self.0.push((name.clone(), value)),
        }
    }

    pub fn setdefault(&mut self, name: &Rc<str>, value: Value) {
        if !self.contains(name) {
            self.0.push((name.clone(), value));
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.0.retain(|(n, _)| &**n != name);
    }

    pub fn names(&self) -> impl Iterator<Item = &Rc<str>> {
        self.0.iter().map(|(n, _)| n)
    }

    pub fn lookup(&self) -> impl Fn(&str) -> Option<Value> + '_ {
        move |n| self.get(n).cloned()
    }
}

/// The state of matching one rule's body.
#[derive(Clone, Debug, Default)]
pub struct Step {
    pub env: Env,
    pub premises: Vec<Ground>,
    pub issues: Issues,
}

impl Step {
    pub fn new(env: Env) -> Step {
        Step { env, premises: vec![], issues: Issues::new() }
    }
}

fn missing_fact(pred: &str, pattern: &[Option<Value>]) -> Rc<Issue> {
    let args: Vec<_> = pattern.iter().map(|a| a.clone().unwrap_or(Value::Any)).collect();
    Issue::new("missing", pred, &args, format!("not stated: {}", show_key(pred, &args, None)))
}

pub fn gap(pred: &str, args: &[Value], gloss: &str) -> Rc<Issue> {
    Issue::new("gap", pred, args, format!("not encoded: {}: {}", gloss, show_key(pred, args, None)))
}

/// Why an expression has no value: a variable not yet bound, an aggregate of nothing, or a
/// problem with the values.
#[derive(Clone, Debug, PartialEq)]
pub enum EvalErr {
    Key(String),
    Nothing(String),
    Problem(String),
}

impl From<ValueProblem> for EvalErr {
    fn from(e: ValueProblem) -> EvalErr {
        EvalErr::Problem(e.0)
    }
}

impl fmt::Display for EvalErr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            EvalErr::Key(n) => write!(f, "{}", crate::text::repr(n)),
            EvalErr::Nothing(t) | EvalErr::Problem(t) => f.write_str(t),
        }
    }
}

pub type EResult<T> = Result<T, EvalErr>;

fn truthy(t: Result<Tri, ValueProblem>) -> EResult<bool> {
    Ok(t? != Tri::False)
}

/// The value of an expression that needs nothing from the model to work out, as eval has it;
/// None for one that does.
fn plain_value(e: &Expr, env: &Env) -> Option<EResult<Value>> {
    match e {
        Expr::Lit(v) => Some(Ok(v.clone())),
        Expr::Implicit => Some(Ok(Value::Bool(true))),
        Expr::Var(n) => Some(env.get(n).cloned().ok_or_else(|| EvalErr::Key(n.to_string()))),
        _ => None,
    }
}

/// Whether a pattern's value matches a value: an unknown matches anything.
fn agree(wanted: &Value, value: &Value) -> EResult<bool> {
    Ok(wanted.is_unknown() || value.is_unknown() || truthy(compare("=", wanted, value))?)
}

/// How a pattern meets a value, as unify has it, where that needs nothing from the model:
/// Some(true) or Some(false) for whether it matches, None for a variable the value binds. None
/// outside, for a pattern the model must work out.
fn meet(pattern: &Expr, value: &Value, env: &Env) -> Option<EResult<Option<bool>>> {
    if pattern.is_wild() || value.is_any() {
        return Some(Ok(Some(true)));
    }
    let yes = Value::Bool(true);
    let wanted = match pattern {
        Expr::Var(n) => match env.get(n) {
            Some(v) => v,
            None => return Some(Ok(None)),
        },
        Expr::Lit(v) => v,
        Expr::Implicit => &yes,
        _ => return None,
    };
    Some(agree(wanted, value).map(Some))
}

/// Positions in a table: all of them, or these.
enum Rows {
    All,
    These(Vec<usize>),
}

impl Rows {
    fn positions(self, len: usize) -> Box<dyn Iterator<Item = usize>> {
        match self {
            Rows::All => Box::new(0..len),
            Rows::These(v) => Box::new(v.into_iter()),
        }
    }
}

fn equal(a: &Value, b: &Value) -> bool {
    compare("=", a, b).map(|t| t != Tri::False).unwrap_or(false)
}

// ---- aggregates

pub fn aggregate(kind: &str, values: &[Value], keys: &[Value], of: &str) -> EResult<Value> {
    match kind {
        "sum" => {
            let mut total = Value::Num(crate::num::Num::zero());
            for v in values {
                total = arith("+", &total, v)?;
            }
            return Ok(total);
        }
        "count" => return Ok(Value::int(values.len() as i64)),
        _ => {}
    }
    if values.is_empty() {
        return Err(EvalErr::Nothing(format!("no {} to take the {} of", of, kind)));
    }
    if values.iter().chain(keys).any(|v| v.is_unknown()) {
        return Ok(Value::Unknown);
    }
    if kind == "min" || kind == "max" {
        let mut acc = values[0].clone();
        for v in &values[1..] {
            acc = call(kind, &[acc, v.clone()])?;
        }
        return Ok(acc);
    }
    // latest: the value of the match latest by the key; matches tied for latest must agree
    let mut top = keys[0].clone();
    for k in &keys[1..] {
        top = call("max", &[top, k.clone()])?;
    }
    let mut found: Vec<Value> = vec![];
    for (v, k) in values.iter().zip(keys) {
        if compare("=", k, &top)? != Tri::False && !found.contains(v) {
            found.push(v.clone());
        }
    }
    if found.len() > 1 {
        return Err(EvalErr::Problem(format!("more than one latest, with different values: {}",
            found.iter().map(show).collect::<Vec<_>>().join(", "))));
    }
    Ok(found.pop().unwrap())
}

/// Each rate applied to the part of the amount above its threshold and not above the next: the
/// total, and each part in words. Nothing at or below the lowest threshold.
pub fn marginal(rates: &[Value], thresholds: &[Value], at: &Value) -> EResult<(Value, Vec<String>)> {
    if at.is_unknown() || rates.iter().chain(thresholds).any(|v| v.is_unknown()) {
        return Ok((Value::Unknown, vec![]));
    }
    if thresholds.iter().any(|t| t.is_any()) {
        return Err(EvalErr::Problem("a row that starts nowhere has no threshold to take a part above".into()));
    }
    let mut order: Vec<usize> = (0..rates.len()).collect();
    let mut trouble = None;
    order.sort_by(|a, b| match compare("<", &thresholds[*a], &thresholds[*b]) {
        Ok(Tri::True) => std::cmp::Ordering::Less,
        Ok(Tri::False) => std::cmp::Ordering::Greater,
        Ok(Tri::Unknown) => std::cmp::Ordering::Equal,
        Err(e) => {
            trouble = Some(e);
            std::cmp::Ordering::Equal
        }
    });
    if let Some(e) = trouble {
        return Err(e.into());
    }
    let mut total = arith("*", at, &Value::int(0))?;
    let mut parts = vec![];
    for (k, &i) in order.iter().enumerate() {
        let low = &thresholds[i];
        if let Some(&j) = order.get(k + 1) {
            if compare("=", &thresholds[j], low)? == Tri::True {
                if !equal(&rates[i], &rates[j]) {
                    return Err(EvalErr::Problem(format!("two rates above {}: {} and {}", show(low),
                        show(&rates[i]), show(&rates[j]))));
                }
                continue;
            }
        }
        if compare(">", at, low)? != Tri::True {
            break;
        }
        let top = match order.get(k + 1) {
            Some(&j) => call("min", &[at.clone(), thresholds[j].clone()])?,
            None => at.clone(),
        };
        let part = arith("-", &top, low)?;
        let tax = arith("*", &part, &rates[i])?;
        parts.push(format!("{} above {} at {} = {}", show(&part), show(low), show(&rates[i]), show(&tax)));
        total = arith("+", &total, &tax)?;
    }
    Ok((total, parts))
}

type Callback<'a> = dyn FnMut(&mut Model, Step, Option<String>) -> EResult<bool> + 'a;

#[derive(Clone)]
struct Pending {
    rule: usize,
    step: Step,
    failed: Option<String>,
    split: usize,
}

struct Time {
    todo: HashSet<Rc<str>>,
    busy: Vec<Rc<str>>,
    pending: HashMap<Rc<str>, Vec<Pending>>, // each term's work at this time
    keyless: Rc<HashMap<Rc<str>, Vec<Pending>>>, // and at every time
    over: Rc<HashMap<Rc<str>, usize>>,
    at: Value,
}

pub type Suppose = HashMap<(Rc<str>, Vec<Value>), Value>;

/// A premise's local changes, evaluated in the enclosing model.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Context {
    pub pred: Rc<str>,
    pub changes: Scope<(Key, Value)>,
}

impl Context {
    pub fn resolve<E>(pred: &Rc<str>, scope: &Scope<Atom>, mut eval: impl FnMut(&Expr) -> Result<Value, E>)
        -> Result<Self, E> {
        let mut assuming = vec![];
        for b in &scope.assuming {
            let args = b.args.iter().map(&mut eval).collect::<Result<Args, E>>()?;
            assuming.push(((b.pred.clone(), args), eval(&b.value)?));
        }
        Ok(Self { pred: pred.clone(), changes: Scope { without: scope.without.clone(), assuming } })
    }
}

pub struct Model {
    pub program: Rc<Program>,
    pub as_of: Option<Date>,
    pub suppose: Suppose,
    pub(crate) without: Exclusions,
    pub(crate) bindings: IndexMap<Key, Value>,
    pub(crate) children: HashMap<Rc<Context>, Model>,
    pub warnings: Vec<Said>,
    pub asked: BTreeSet<Rc<Issue>>, // every open judgment met, needed or not
    pub tables: IndexMap<Rc<str>, IndexMap<Args, Cell>>,
    pub insts: Vec<Instance>,
    indexes: HashMap<(Rc<str>, Vec<usize>), HashMap<Option<Vec<Value>>, Vec<usize>>>,
    now: HashMap<Rc<str>, Value>, // a predicate resting on itself: the time being worked out
    time: Option<Time>,           // for a group of them: what is still to do at that time
    given: HashMap<Rc<str>, Vec<usize>>, // a term worked out for the arguments given: its rules
    worked_given: HashSet<(Rc<str>, Args)>,
    denials: HashMap<Rc<str>, Vec<usize>>,
    pub answers: IndexMap<Key, usize>,
    settled: HashSet<Key>,
    pub contested: IndexMap<Key, Vec<usize>>,
    forced: HashMap<Key, Issues>,
    pub violations: Vec<Violation>,
    /// a table of ranges read for a period its rows do not settle: the reading that says so
    straddles: HashMap<Key, InstId>,
}

fn key_of(pred: &str, args: &[Value]) -> Key {
    (pred.into(), args.into())
}

impl Model {
    pub fn new(program: Rc<Program>, as_of: Option<Date>, suppose: Suppose) -> Model {
        Self::build(program, as_of, suppose, Exclusions::default(), IndexMap::new(), None)
    }

    fn build(program: Rc<Program>, as_of: Option<Date>, suppose: Suppose, without: Exclusions,
             bindings: IndexMap<Key, Value>, plan: Option<&ScopePlan>) -> Model {
        let mut m = Model {
            without, bindings, children: HashMap::new(),
            warnings: program.warnings.clone(),
            program, as_of, suppose, asked: BTreeSet::new(), tables: IndexMap::new(), insts: vec![],
            indexes: HashMap::new(), now: HashMap::new(), time: None, given: HashMap::new(),
            worked_given: HashSet::new(),
            denials: HashMap::new(), answers: IndexMap::new(), settled: HashSet::new(), contested: IndexMap::new(),
            forced: HashMap::new(), violations: vec![], straddles: HashMap::new(),
        };
        m.accept_denials();
        m.accept_answers();
        m.accept_challenges();
        // Premises a contradiction finds all so are each undecided, and so is all that rests on
        // them; worked out again with them so, that may bring others in reach, and so on.
        let before = m.warnings.clone();
        let mut found: HashSet<(usize, Vec<(Rc<str>, String)>)> = HashSet::new();
        loop {
            if let Err(e) = m.run(plan) {
                panic!("{}", e);
            }
            let all = m.contradicted(plan).unwrap_or_else(|e| panic!("{}", e));
            let new: Vec<_> = all.into_iter().filter(|(k, _)| !found.contains(k)).collect();
            if new.is_empty() {
                break;
            }
            for (key, v) in new {
                found.insert(key);
                for inst in v.read() {
                    let k = key_of(&m.insts[inst].pred, &m.insts[inst].args);
                    m.forced.entry(k).or_default().extend(v.issues.iter().cloned());
                }
                m.violations.push(v);
            }
            m.warnings = before.clone();
            m.asked = BTreeSet::new();
            m.tables = IndexMap::new();
            m.straddles = HashMap::new();
            m.indexes = HashMap::new();
            m.now = HashMap::new();
            m.time = None;
            m.given = HashMap::new();
            m.worked_given = HashSet::new();
        }
        m
    }

    pub fn plain(program: Rc<Program>) -> Model {
        Model::new(program, None, Suppose::new())
    }

    pub fn inst(&self, i: InstId) -> &Instance {
        &self.insts[i]
    }

    // ---- what counts as established

    fn in_time(&self, on: Date) -> bool {
        self.as_of.map(|a| on <= a).unwrap_or(true)
    }

    pub fn resolve_party(pattern: &Expr, decl: &Decl, args: &[Value]) -> Option<Value> {
        if let Expr::Lit(v) = pattern {
            return Some(v.clone());
        }
        for (p, a) in decl.atom.args.iter().zip(args) {
            if p == pattern {
                return Some(a.clone());
            }
        }
        None
    }

    fn competent(&mut self, e: &Event, decl: &Decl, args: &[Value]) -> bool {
        let competent: Vec<Option<Value>> = {
            let mut out: Vec<Option<Value>> = vec![];
            for p in &decl.attesters {
                let who = Model::resolve_party(p, decl, args);
                if !out.contains(&who) {
                    out.push(who);
                }
            }
            out
        };
        if !e.attested.iter().any(|(who, _)| competent.contains(&Some(who.clone()))) {
            let names: Vec<String> = e.attested.iter().map(|(w, _)| w.to_string()).collect();
            let mut only: Vec<String> = competent.iter()
                .map(|c| c.as_ref().map(show).unwrap_or_else(|| "None".into())).collect();
            only.sort();
            self.warnings.push(Said::new(&e.where_, format!("{} ignored: {} cannot attest it, only {}",
                show_key(&e.atom.pred, args, None), names.join(", "), only.join(" or "))));
            return false;
        }
        true
    }

    fn accept_denials(&mut self) {
        let program = self.program.clone();
        for (id, e) in program.denials.iter().enumerate() {
            let pred = &e.atom.pred;
            if self.without.predicates.contains(pred) {
                continue;
            }
            if let Some(on) = e.on {
                let args: Args = e.atom.args.iter().map(|a| a.lit_value().unwrap().clone()).collect();
                if !self.in_time(on) || !self.competent(e, &program.facts[pred], &args) {
                    continue;
                }
            }
            self.denials.entry(pred.clone()).or_default().push(id);
        }
    }

    /// A denial with an open argument closes only the matching list. Its stated
    /// members remain in the ledger and take precedence over "no more".
    pub fn denial(&self, pred: &str, pattern: &[Option<Value>]) -> Option<usize> {
        self.denials.get(pred)?.iter().copied().find(|&id| {
            let args = &self.program.denials[id].atom.args;
            args.len() == pattern.len() && args.iter().zip(pattern).all(|(a, p)| {
                let v = a.lit_value().unwrap();
                v.is_any() || Some(v) == p.as_ref()
            })
        })
    }

    fn accept_events(&mut self) -> IndexMap<(Rc<str>, Args, Value), Rc<Event>> {
        let program = self.program.clone();
        let mut merged: IndexMap<(Rc<str>, Args, Value), Rc<Event>> = IndexMap::new();
        for e in &program.events {
            if !self.in_time(e.on.unwrap()) {
                continue;
            }
            let decl = &program.facts[&e.atom.pred];
            let args: Args = e.atom.args.iter().map(|a| a.lit_value().unwrap().clone()).collect();
            let value = e.atom.value.lit_value().cloned().unwrap_or(Value::Bool(true));
            if !matches!(decl.atom.value, Expr::Var(_)) && !matches!(value, Value::Bool(_)) {
                self.warnings.push(Said::new(&e.where_, format!("{} takes yes or no; ignored", e.atom.pred)));
                continue;
            }
            if !self.competent(e, decl, &args) {
                continue;
            }
            let key = (e.atom.pred.clone(), args, value);
            if let Some(old) = merged.get(&key) {
                let mut attested = old.attested.clone();
                for a in &e.attested {
                    if !attested.contains(a) {
                        attested.push(a.clone());
                    }
                }
                let on = old.on.min(e.on);
                let merged_event = Event { atom: old.atom.clone(), on, attested, where_: old.where_.clone(), because: None };
                merged.insert(key, Rc::new(merged_event));
            } else {
                merged.insert(key, Rc::new(e.clone()));
            }
        }
        merged
    }

    fn accept_answers(&mut self) {
        let program = self.program.clone();
        let mut order: Vec<usize> = (0..program.answers.len()).collect();
        order.sort_by_key(|i| program.answers[*i].on);
        for i in order {
            let a = &program.answers[i];
            if !self.in_time(a.on) {
                continue;
            }
            let decl = &program.judgments[&a.atom.pred];
            let args: Vec<Value> = a.atom.args.iter().map(|x| x.lit_value().unwrap().clone()).collect();
            let key = key_of(&a.atom.pred, &args);
            if Some(&a.for_) == Model::resolve_party(&decl.settled_by, decl, &args).as_ref() {
                self.answers.insert(key.clone(), i);
                self.settled.insert(key);
            } else if Some(&a.for_) == Model::resolve_party(&decl.answered_by, decl, &args).as_ref() {
                if !self.settled.contains(&key) {
                    self.answers.insert(key, i);
                }
            } else {
                self.warnings.push(Said::new(&a.where_, format!("{} ignored: {} may not answer it",
                    show_key(&a.atom.pred, &args, None), show(&a.for_))));
            }
        }
    }

    fn accept_challenges(&mut self) {
        let program = self.program.clone();
        for (i, c) in program.challenges.iter().enumerate() {
            if !self.in_time(c.on) {
                continue;
            }
            let decl = &program.judgments[&c.atom.pred];
            let args: Vec<Value> = c.atom.args.iter().map(|x| x.lit_value().unwrap().clone()).collect();
            let key = key_of(&c.atom.pred, &args);
            if Some(&c.by) != Model::resolve_party(&decl.open_to, decl, &args).as_ref() {
                self.warnings.push(Said::new(&c.where_, format!("{}: it is not open to {} to challenge it",
                    show_key(&c.atom.pred, &args, None), show(&c.by))));
            } else if self.answers.contains_key(&key) && !self.settled.contains(&key) {
                self.contested.entry(key).or_default().push(i);
            }
        }
    }

    /// (yes/no/the value or None, the recorded answer if there is one)
    pub fn answer_to(&self, pred: &str, args: &[Value]) -> (Option<Value>, Option<usize>) {
        if let Some(v) = self.suppose.get(&(pred.into(), args.to_vec())) {
            return (Some(v.clone()), None);
        }
        match self.answers.get(&key_of(pred, args)) {
            Some(i) => (Some(self.program.answers[*i].answer.clone()), Some(*i)),
            None => (None, None),
        }
    }

    pub fn question(&self, pred: &str, args: &[Value]) -> String {
        let decl = &self.program.judgments[pred];
        let mut text = decl.question.clone();
        for (p, a) in decl.atom.args.iter().zip(args) {
            if let Expr::Var(n) = p {
                text = text.replace(&format!("{{{}}}", n), &show(a));
            }
        }
        text
    }

    // ---- running

    fn new_instance(&mut self, inst: Instance) -> InstId {
        self.insts.push(inst);
        self.insts.len() - 1
    }

    fn run(&mut self, plan: Option<&ScopePlan>) -> EResult<()> {
        let needed = |p: &Rc<str>| plan.is_none_or(|plan| plan.predicates.contains(p));
        let program = self.program.clone();
        let mut by_pred: HashMap<Rc<str>, Vec<usize>> = HashMap::new();
        for (i, r) in program.rules.iter().enumerate() {
            if needed(&r.key.pred) && !self.without.excludes(r) {
                by_pred.entry(r.key.pred.clone()).or_default().push(i);
            }
        }
        let mut by_key: HashMap<Rc<str>, IndexMap<Args, Vec<InstId>>> = HashMap::new();
        for ((pred, args, value), e) in self.accept_events() {
            if !needed(&pred) || self.without.predicates.contains(&pred) {
                continue;
            }
            let id = self.new_instance(Instance {
                pred: pred.clone(), args: args.clone(), value: Some(value), rule: None, status: IN, premises: vec![],
                issues: Issues::new(), reason: String::new(), env: Env::default(), due: None, event: Some(e),
                defeated_by: None, final_: None, given: false,
            });
            by_key.entry(pred).or_default().entry(args).or_default().push(id);
        }
        for a in &program.assumptions {
            if !needed(&a.atom.pred) || self.without.predicates.contains(&a.atom.pred) {
                continue;
            }
            // stubs: values assumed for law not encoded
            let args: Args = a.atom.args.iter().map(|x| x.lit_value().unwrap().clone()).collect();
            let id = self.new_instance(Instance {
                pred: a.atom.pred.clone(), args: args.clone(), value: a.atom.value.lit_value().cloned(), rule: None,
                status: IN, premises: vec![], issues: Issues::new(), reason: String::new(), env: Env::default(),
                due: None, event: Some(Rc::new(a.clone())), defeated_by: None, final_: None, given: false,
            });
            by_key.entry(a.atom.pred.clone()).or_default().entry(args).or_default().push(id);
        }
        let empty = vec![];
        for pred in &program.order {
            if !needed(pred) {
                continue;
            }
            let mut found = by_key.remove(pred).unwrap_or_default();
            let rules = by_pred.get(pred).unwrap_or(&empty);
            if program.demand.contains(pred) {
                self.given.insert(pred.clone(), self.targets_first(rules));
                let bound = self.bound_cells(pred);
                self.tables.insert(pred.clone(), bound);
                continue;
            }
            if let Some(group) = program.groups.get(pred) {
                if !self.tables.contains_key(pred) {
                    let rules: HashMap<Rc<str>, Vec<usize>> = group.iter()
                        .map(|p| (p.clone(), self.targets_first(by_pred.get(p).unwrap_or(&empty)))).collect();
                    self.run_over_time(group, &rules)?;
                }
                continue;
            }
            let ordered = self.targets_first(rules);
            for &rule in &ordered {
                let body = &program.rules[rule].body;
                self.match_body(body, 0, Step::default(), &mut |m, step, failed| {
                    for inst in m.fire_matched(rule, step, failed, &found)? {
                        let args = m.insts[inst].args.clone();
                        found.entry(args).or_default().push(inst);
                    }
                    Ok(false)
                })?;
            }
            let mut table = self.bound_cells(pred);
            for (k, v) in found {
                if table.contains_key(&k) {
                    continue;
                }
                let cell = self.settle(pred, &k, v);
                table.insert(k, cell);
            }
            if program.hybrid.contains(pred) {
                for k in table.keys() {
                    self.worked_given.insert((pred.clone(), k.clone()));
                }
                self.given.insert(pred.clone(), ordered);
            }
            self.tables.insert(pred.clone(), table);
        }
        Ok(())
    }

    /// One hypothetical value replaces all competing evidence for its exact key.
    fn bound_cells(&mut self, pred: &Rc<str>) -> IndexMap<Args, Cell> {
        let mut table = IndexMap::new();
        for idx in 0..self.bindings.len() {
            let ((p, args), value) = self.bindings.get_index(idx).unwrap();
            if p != pred {
                continue;
            }
            let (args, value) = (args.clone(), value.clone());
            let id = self.new_instance(Instance {
                pred: p.clone(), args: args.clone(), value: Some(value), rule: None, status: IN, premises: vec![],
                issues: Issues::new(), reason: "assumed in this scope".into(), env: Env::default(),
                due: None, event: None, defeated_by: None, final_: None, given: false,
            });
            self.worked_given.insert((pred.clone(), args.clone()));
            table.insert(args.clone(), self.settle(pred, &args, vec![id]));
        }
        table
    }

    /// Terms that rest on themselves, and on each other, at earlier times: each time in turn,
    /// from the earliest.
    fn run_over_time(&mut self, group: &[Rc<str>], rules: &HashMap<Rc<str>, Vec<usize>>) -> EResult<()> {
        let program = self.program.clone();
        let over: HashMap<Rc<str>, usize> = group.iter().map(|p| (p.clone(), program.terms[p].over.unwrap())).collect();
        let mut pending: HashMap<Rc<str>, IndexMap<Value, Vec<Pending>>> =
            group.iter().map(|p| (p.clone(), IndexMap::new())).collect();
        let mut keyless: HashMap<Rc<str>, Vec<Pending>> = group.iter().map(|p| (p.clone(), vec![])).collect();
        for pred in group {
            self.tables.insert(pred.clone(), IndexMap::new());
            for &rule in &rules[pred] {
                let r = &program.rules[rule];
                let split = first_read(r, group);
                let k = over[pred];
                self.match_body(&r.body[..split], 0, Step::default(), &mut |m, mut step, failed| {
                    let at = &r.key.args[k];
                    match m.eval(at, &mut step) {
                        Err(EvalErr::Key(_)) => {
                            // takes another out of play, for keys that rule gives
                            keyless.get_mut(pred).unwrap().push(Pending { rule, step, failed, split });
                        }
                        Err(EvalErr::Nothing(_)) => {}
                        Err(EvalErr::Problem(e)) => {
                            m.warnings.push(Said::new(&r.where_, format!("{}: {}", r.label, e)));
                        }
                        Ok(t) => {
                            if !t.is_unknown() {
                                pending.get_mut(pred).unwrap().entry(t).or_default()
                                    .push(Pending { rule, step, failed, split });
                            }
                        }
                    }
                    Ok(false)
                })?;
            }
        }
        let mut times: Vec<Value> = vec![];
        let mut seen: HashSet<&Value> = HashSet::new();
        for p in group {
            for t in pending[p].keys() {
                if seen.insert(t) {
                    times.push(t.clone());
                }
            }
        }
        times.sort();
        let (keyless, over) = (Rc::new(keyless), Rc::new(over));
        for t in times {
            for pred in group {
                self.now.insert(pred.clone(), t.clone());
            }
            let work = pending.iter_mut()
                .filter_map(|(p, at)| at.swap_remove(&t).map(|w| (p.clone(), w))).collect();
            self.time = Some(Time {
                todo: group.iter().cloned().collect(), busy: vec![], pending: work,
                keyless: keyless.clone(), over: over.clone(), at: t,
            });
            for pred in group {
                self.work_out(pred)?;
            }
        }
        for pred in group {
            self.now.remove(pred);
        }
        self.time = None;
        Ok(())
    }

    /// One term of a group, at the time being worked out.
    fn work_out(&mut self, pred: &Rc<str>) -> EResult<()> {
        let program = self.program.clone();
        let (t, k, work) = {
            let time = self.time.as_mut().unwrap();
            if !time.todo.contains(pred) {
                return Ok(());
            }
            if let Some(i) = time.busy.iter().position(|p| p == pred) {
                let mut circle: Vec<Rc<str>> = time.busy[i..].to_vec();
                circle.push(pred.clone());
                let at = show(&time.at);
                let by_way = if circle.len() > 2 {
                    format!(" (by way of {})", circle[1..circle.len() - 1].iter().map(|s| s.to_string())
                        .collect::<Vec<_>>().join(" and "))
                } else {
                    String::new()
                };
                return Err(EvalErr::Problem(format!("{} at {} rests on itself at {}{}: only earlier values may be read",
                    pred, at, at, by_way)));
            }
            time.busy.push(pred.clone());
            let mut work: Vec<Pending> = time.pending.get(pred).cloned().unwrap_or_default();
            work.extend(time.keyless[pred].iter().cloned());
            (time.at.clone(), time.over[pred], work)
        };
        let mut found: IndexMap<Args, Vec<InstId>> = IndexMap::new();
        let result = (|| -> EResult<()> {
            for p in work {
                let rule = p.rule;
                let take = |m: &mut Model, step: Step, failed: Option<String>, found: &mut IndexMap<Args, Vec<InstId>>| -> EResult<()> {
                    for inst in m.fire_matched(rule, step, failed, found)? {
                        if truthy(compare("=", &m.insts[inst].args[k], &t))? {
                            let args = m.insts[inst].args.clone();
                            found.entry(args).or_default().push(inst);
                        }
                    }
                    Ok(())
                };
                if p.failed.is_some() {
                    take(self, p.step.clone(), p.failed.clone(), &mut found)?;
                } else {
                    let body = &program.rules[rule].body;
                    self.match_body(body, p.split, p.step.clone(), &mut |m, step, failed| {
                        take(m, step, failed, &mut found)?;
                        Ok(false)
                    })?;
                }
            }
            Ok(())
        })();
        if let Some(time) = self.time.as_mut() {
            time.busy.retain(|p| p != pred);
        }
        result?;
        for (args, insts) in found {
            let cell = self.settle(pred, &args, insts);
            self.tables.get_mut(pred).unwrap().insert(args, cell);
        }
        self.indexes.retain(|w, _| &w.0 != pred);
        self.time.as_mut().unwrap().todo.remove(pred);
        Ok(())
    }

    /// A term worked out for the arguments it is read with, the first time it is.
    fn work_out_given(&mut self, pred: &Rc<str>, args: &[Value]) -> EResult<()> {
        if args.iter().any(|a| a.is_unknown() || a.is_any()) {
            return Ok(());
        }
        let args: Args = args.into();
        if !self.worked_given.insert((pred.clone(), args.clone())) {
            return Ok(());
        }
        let program = self.program.clone();
        let mut found: IndexMap<Args, Vec<InstId>> = IndexMap::new();
        let rules = self.given[pred].clone();
        for rule in rules {
            let r = &program.rules[rule];
            let mut env = Env::default();
            let mut all = true;
            for (p, a) in r.key.args.iter().zip(args.iter()) {
                if !self.unify(p, a, &mut env)? {
                    all = false;
                    break;
                }
            }
            if !all {
                continue;
            }
            self.match_body(&r.body, 0, Step::new(env), &mut |m, step, failed| {
                for inst in m.fire_matched(rule, step, failed, &found)? {
                    // worked out for these arguments: its key was given, not bound by its body
                    m.insts[inst].given = true;
                    if *m.insts[inst].args == *args {
                        found.entry(args.clone()).or_default().push(inst);
                    }
                }
                Ok(false)
            })?;
        }
        if let Some(insts) = found.swap_remove(&args) {
            let cell = self.settle(pred, &args, insts);
            self.tables.get_mut(pred).unwrap().insert(args, cell);
        } else {
            self.tables.get_mut(pred).unwrap().shift_remove(&args);
        }
        self.indexes.retain(|w, _| &w.0 != pred);
        Ok(())
    }

    pub fn cells(&self, pred: &str) -> Option<&IndexMap<Args, Cell>> {
        self.tables.get(pred)
    }

    /// The cell for a key, worked out first if it is worked out for the arguments it is read with.
    pub fn cell(&mut self, pred: &str, args: &[Value]) -> Option<Cell> {
        if let Some((p, _)) = self.given.get_key_value(pred) {
            let p = p.clone();
            if let Err(e) = self.work_out_given(&p, args) {
                panic!("{}", e);
            }
        }
        self.tables.get(pred).and_then(|t| t.get(args)).cloned()
    }

    pub fn cell_try(&mut self, pred: &str, args: &[Value]) -> EResult<Option<Cell>> {
        if let Some((p, _)) = self.given.get_key_value(pred) {
            let p = p.clone();
            self.work_out_given(&p, args)?;
        }
        Ok(self.tables.get(pred).and_then(|t| t.get(args)).cloned())
    }

    /// Where nothing holds for a ground key and its declaration (or table) takes a value otherwise:
    /// an established instance for that value, with a verifiable proof.
    pub fn otherwise_instance(&mut self, pred: &str, args: &[Value]) -> EResult<Option<InstId>> {
        if self.program.otherwise_expr(pred).is_none() || args.iter().any(|a| a.is_unknown() || a.is_any()) {
            return Ok(None);
        }
        if let Some(c) = self.cell_try(pred, args)? {
            if !c.holding.is_empty() {
                return Ok(None);
            }
        }
        let pred_rc: Rc<str> = Rc::from(pred);
        if self.holds_any(&pred_rc, args)? {
            return Ok(None);
        }
        let Some(v) = self.otherwise_of(pred, args)? else { return Ok(None) };
        let reason = if self.program.facts.contains_key(pred) {
            "nothing stated: the value otherwise"
        } else {
            "nothing concluded: the value otherwise"
        };
        let inst = self.new_instance(Instance {
            pred: pred_rc, args: args.into(), value: Some(v), rule: None, status: IN,
            premises: vec![], issues: Issues::new(), reason: reason.into(), env: Env::default(),
            due: None, event: None, defeated_by: None, final_: Some(IN), given: false,
        });
        Ok(Some(inst))
    }

    /// The cell for a key, or a cell holding its `otherwise` value where nothing holds for it.
    pub fn cell_or_otherwise(&mut self, pred: &str, args: &[Value]) -> Option<Cell> {
        let cell = self.cell(pred, args);
        if cell.as_ref().map(|c| !c.holding.is_empty()).unwrap_or(false) {
            return cell;
        }
        if let Ok(Some(inst)) = self.otherwise_instance(pred, args) {
            let mut instances = cell.map(|c| c.instances).unwrap_or_default();
            instances.push(inst);
            return Some(Cell { instances, holding: vec![inst] });
        }
        let pattern: Vec<_> = args.iter().cloned().map(Some).collect();
        if matches!(self.absence(pred, &pattern), Ok(Absence::Open)) {
            let issue = missing_fact(pred, &pattern);
            let id = self.new_instance(Instance {
                pred: pred.into(), args: args.into(), value: Some(Value::Unknown), rule: None, status: UNDECIDED,
                premises: vec![], reason: issue.text.clone(), issues: [issue].into(), env: Env::default(),
                due: None, event: None, defeated_by: None, final_: Some(UNDECIDED), given: false,
            });
            return Some(Cell { instances: vec![id], holding: vec![id] });
        }
        cell
    }

    pub fn winner(&self, cell: &Cell) -> Option<InstId> {
        cell.holding.first().copied().filter(|i| self.insts[*i].final_ == Some(IN))
    }

    pub fn undecided(&self, cell: &Cell) -> bool {
        !cell.holding.is_empty() && self.winner(cell).is_none()
    }

    pub fn cell_issues(&self, cell: &Cell) -> Issues {
        let mut out = Issues::new();
        for i in &cell.holding {
            out.extend(self.insts[*i].issues.iter().cloned());
        }
        out
    }

    /// A rule after those it takes out of play, so that it can speak of what they conclude.
    fn targets_first(&self, rules: &[usize]) -> Vec<usize> {
        let program = &self.program;
        let mut by_label: HashMap<&str, Vec<usize>> = HashMap::new();
        for &r in rules {
            by_label.entry(&program.rules[r].label).or_default().push(r);
        }
        let mut out = vec![];
        let mut done = HashSet::new();
        fn visit(r: usize, program: &Program, by_label: &HashMap<&str, Vec<usize>>, done: &mut HashSet<usize>,
                 out: &mut Vec<usize>) {
            if !done.insert(r) {
                return;
            }
            for t in &program.rules[r].targets {
                for &target in by_label.get(&**t).map(|v| v.as_slice()).unwrap_or(&[]) {
                    visit(target, program, by_label, done, out);
                }
            }
            out.push(r);
        }
        for &r in rules {
            visit(r, program, &by_label, &mut done, &mut out);
        }
        out
    }

    /// For a rule that only takes others out of play: the keys they conclude that fit its own.
    fn from_targets(&mut self, rule: usize, step: &Step, found: &IndexMap<Args, Vec<InstId>>)
        -> EResult<Vec<(Args, Step)>> {
        let program = self.program.clone();
        let r = &program.rules[rule];
        let mut out = vec![];
        for (args, insts) in found {
            let targeted = insts.iter().any(|i| match self.insts[*i].rule {
                Some(x) => r.targets.contains(&program.rules[x].label),
                None => false,
            });
            if !targeted {
                continue;
            }
            let mut env = step.env.clone();
            let mut all = true;
            for (p, a) in r.key.args.iter().zip(args.iter()) {
                if !self.unify(p, a, &mut env)? {
                    all = false;
                    break;
                }
            }
            if all {
                let mut nxt = step.clone();
                nxt.env = env;
                out.push((args.clone(), nxt));
            }
        }
        Ok(out)
    }

    fn fire_matched(&mut self, rule: usize, mut step: Step, failed: Option<String>,
                    found: &IndexMap<Args, Vec<InstId>>) -> EResult<Vec<InstId>> {
        let program = self.program.clone();
        let r = &program.rules[rule];
        let mut args = vec![];
        let mut error = None;
        for a in &r.key.args {
            if a.is_wild() {
                args.push(Value::Any);
                continue;
            }
            match self.eval(a, &mut step) {
                Ok(v) => args.push(v),
                Err(e) => {
                    error = Some(e);
                    break;
                }
            }
        }
        let keyed = match error {
            None => vec![(Args::from(args), step)],
            Some(EvalErr::Key(_)) => {
                if r.head.is_some() {
                    return Ok(vec![]); // failed before it said what it was about
                }
                self.from_targets(rule, &step, found)?
            }
            Some(EvalErr::Nothing(_)) => return Ok(vec![]),
            Some(EvalErr::Problem(e)) => {
                self.warnings.push(Said::new(&r.where_, format!("{}: {}", r.label, e)));
                return Ok(vec![]);
            }
        };
        let mut out = vec![];
        for (args, step) in keyed {
            out.push(self.instance(rule, step, failed.clone(), args)?);
        }
        Ok(out)
    }

    fn instance(&mut self, rule: usize, mut step: Step, failed: Option<String>, args: Args) -> EResult<InstId> {
        let program = self.program.clone();
        let r = &program.rules[rule];
        let (mut status, mut reason) = match &failed {
            Some(f) => (OUT, f.clone()),
            None => (IN, String::new()),
        };
        if failed.is_none() && !self.in_force(r, &mut step)? {
            status = OUT;
            reason = "not in force on that date".into();
        }
        let mut value = None;
        let mut due = None;
        let outcome = (|| -> EResult<()> {
            let Some(head) = &r.head else { return Ok(()) };
            if status == OUT {
                return Ok(());
            }
            if let Expr::Unencoded = head.value {
                value = Some(Value::Unknown);
                step.issues.insert(gap(&r.key.pred, &args, if r.gloss.is_empty() { &r.label } else { &r.gloss }));
                return Ok(());
            }
            let v = self.eval(&head.value, &mut step)?;
            value = Some(v.clone());
            if let Some(term) = program.terms.get(&r.key.pred) {
                if !v.is_unknown() {
                    let name = term.atom.value.var_name().map(|n| n.to_string()).unwrap_or_else(|| "its value".into());
                    if let Some(trouble) = mismatch(&name, term.value_type.as_ref(), &v) {
                        return Err(EvalErr::Problem(trouble));
                    }
                }
            }
            if &*r.key.pred == "owes" && !v.is_unknown() && !matches!(&v, Value::Qty(q) if q.unit().is_some()) {
                return Err(EvalErr::Problem(format!("an obligation is an amount in one unit, not {}", show(&v))));
            }
            if let Some(d) = &r.due {
                due = Some(self.eval(d, &mut step)?);
            }
            Ok(())
        })();
        match outcome {
            Ok(()) => {}
            Err(EvalErr::Nothing(e)) => {
                // a term it reads has no value: it does not hold
                status = OUT;
                reason = e;
                value = None;
            }
            Err(EvalErr::Problem(e)) => {
                step.issues.insert(Issue::new("error", &r.key.pred, &args, format!("{}: {}", r.label, e)));
                value = Some(Value::Unknown);
            }
            Err(k) => return Err(k),
        }
        if status == IN && !step.issues.is_empty() {
            status = UNDECIDED;
        }
        Ok(self.new_instance(Instance {
            pred: r.key.pred.clone(), args, value, rule: Some(rule), status, premises: step.premises,
            issues: step.issues, reason, env: step.env, due, event: None, defeated_by: None, final_: None,
            given: false,
        }))
    }

    fn in_force(&mut self, r: &Rule, step: &mut Step) -> EResult<bool> {
        if r.periods.is_empty() {
            return Ok(true);
        }
        let at = self.eval(r.at.as_ref().unwrap(), step)?;
        for (s, u) in &r.periods {
            let after = match s {
                None => true,
                Some(s) => le(&Value::Date(*s), &at)?,
            };
            let before = match u {
                None => true,
                Some(u) => le(&at, &Value::Date(*u))?,
            };
            if after && before {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Evaluate any nested lookups or aggregates inside an atom's arguments or value into literals,
    /// recording their premises and issues in `step`.
    fn resolve_atom_exprs(&mut self, atom: &Atom, step: &mut Step) -> EResult<Atom> {
        let needs = |e: &Expr| inside(e).into_iter().any(|y| matches!(y, Expr::Lookup(..) | Expr::Sum(_) | Expr::AggList(..)));
        if !atom.args.iter().chain([&atom.value]).any(needs) {
            return Ok(atom.clone());
        }
        let mut args = Vec::with_capacity(atom.args.len());
        for a in &atom.args {
            args.push(if needs(a) { Expr::Lit(self.eval(a, step)?) } else { a.clone() });
        }
        let value = if needs(&atom.value) { Expr::Lit(self.eval(&atom.value, step)?) } else { atom.value.clone() };
        Ok(Atom { pred: atom.pred.clone(), args, value })
    }

    /// Tables, on-demand results, and proof instance numbers are local to a scope. Share
    /// them only between reads of the same predicate with identical concrete changes.
    pub(crate) fn child(&mut self, context: Rc<Context>) -> &mut Model {
        self.children.entry(context.clone()).or_insert_with(|| {
            let without = self.without.including(&context.changes.without);
            let plan = &self.program.scopes[&(context.pred.clone(), without.clone())];
            let mut bindings = self.bindings.clone();
            bindings.retain(|(p, _), _| !context.changes.without.predicates.contains(p));
            let mut suppose = self.suppose.clone();
            for ((p, args), value) in &context.changes.assuming {
                if self.program.judgments.contains_key(p) {
                    suppose.insert((p.clone(), args.to_vec()), value.clone());
                }
                bindings.insert((p.clone(), args.clone()), value.clone());
            }
            Self::build(self.program.clone(), self.as_of, suppose, without, bindings, Some(plan))
        })
    }

    pub(crate) fn scoped_steps(&mut self, atom: &Atom, scope: &Scope<Atom>, mut step: Step)
        -> EResult<Vec<(Step, Option<String>)>> {
        let context = Rc::new(Context::resolve(&atom.pred, scope, |e| self.eval(e, &mut step))?);
        for ((p, args), value) in &context.changes.assuming {
            // An open judgment can leave an input unknown. Its issues are already on
            // the enclosing step, so type-check only the values actually known.
            let known = |v: &Value| if v.is_unknown() { Expr::Wild } else { Expr::Lit(v.clone()) };
            let b = Atom::valued(p.clone(), args.iter().map(known).collect(), known(value));
            if let Some(why) = assumption_trouble(self.program.declared(p).unwrap(), &b) {
                return Err(EvalErr::Problem(why));
            }
        }
        let read = Premise::Atom(self.resolve_atom_exprs(atom, &mut step)?);
        let mut results = vec![];
        let child = self.child(context.clone());
        child.match_body(&[read], 0, Step::new(step.env.clone()), &mut |_, inner, failed| {
            let mut next = step.clone();
            next.env = inner.env;
            next.issues.extend(inner.issues);
            next.premises.push(Ground::Scoped { context: context.clone(), premises: inner.premises });
            results.push((next, failed));
            Ok(false)
        })?;
        let asked = child.asked.clone();
        self.asked.extend(asked);
        Ok(results)
    }

    /// Call f with (step, None) for each way the body holds or may hold, and (step, reason) for
    /// each way it got as far as a test and failed it. f answers whether to stop; so does this.
    pub fn match_body(&mut self, body: &[Premise], i: usize, step: Step, f: &mut Callback) -> EResult<bool> {
        if i == body.len() {
            return f(self, step, None);
        }
        let lit = &body[i];
        if let Premise::Scoped(atom, scope) = lit {
            let results = match self.scoped_steps(atom, scope, step.clone()) {
                Ok(results) => results,
                Err(EvalErr::Nothing(e)) => return f(self, step, Some(e)),
                Err(EvalErr::Problem(e)) => {
                    self.warnings.push(Said::plain(format!("{}: {}", atom.pred, e)));
                    return f(self, step, Some(e));
                }
                Err(k) => return Err(k),
            };
            for (next, failed) in results {
                let stop = match failed {
                    None => self.match_body(body, i + 1, next, f)?,
                    Some(_) => f(self, next, failed)?,
                };
                if stop {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        if let Premise::Atom(atom) = lit {
            let mut step = step;
            let resolved = match self.resolve_atom_exprs(atom, &mut step) {
                Ok(a) => a,
                Err(EvalErr::Nothing(e)) => return f(self, step, Some(e).filter(|e| !e.is_empty())),
                Err(EvalErr::Problem(e)) => {
                    self.warnings.push(Said::plain(format!("{}: {}", atom.pred, e)));
                    return f(self, step, Some(e).filter(|e| !e.is_empty()));
                }
                Err(k) => return Err(k),
            };
            let mut hits = match self.lookup(&resolved, &step.env) {
                Ok(h) => h,
                Err(EvalErr::Nothing(e)) => return f(self, step, Some(e).filter(|e| !e.is_empty())),
                Err(EvalErr::Problem(e)) => {
                    self.warnings.push(Said::plain(format!("{}: {}", resolved.pred, e)));
                    return f(self, step, Some(e).filter(|e| !e.is_empty()));
                }
                Err(k) => return Err(k),
            };
            if hits.is_empty() {
                if let Some(default) = self.by_default(&resolved, &step)? {
                    return self.match_body(body, i + 1, default, f);
                }
                if self.program.facts.contains_key(&resolved.pred) {
                    let pattern = self.pattern(&resolved, &step.env)?;
                    if let Some(args) = pattern.iter().cloned().collect::<Option<Args>>() {
                        if self.unstated(&resolved.pred, &args, &mut step)? {
                            if let Expr::Var(n) = &resolved.value {
                                step.env.setdefault(n, Value::Unknown);
                            }
                            return self.match_body(body, i + 1, step, f);
                        }
                    }
                }
                if let Some(missing) = self.missing_row(&resolved, &mut step)? {
                    return self.match_body(body, i + 1, missing, f);
                }
                return Ok(false);
            }
            if resolved.args.iter().chain([&resolved.value]).any(|a| a.is_wild()) {
                hits.sort_by_key(|(inst, _)| self.insts[*inst].final_ != Some(IN));
            }
            let mut sure: HashSet<Env> = HashSet::new();
            let mut tried: HashSet<(Env, Issues)> = HashSet::new();
            for (inst, env) in hits {
                // One witness is enough: the same bindings again would prove the same thing. So
                // would an undecided reading with the same bindings, left open on the same issues;
                // trying each would multiply, layer upon layer, conclusions all alike.
                if sure.contains(&env) {
                    continue;
                }
                if self.insts[inst].final_ == Some(IN) {
                    sure.insert(env.clone());
                } else if !tried.insert((env.clone(), self.insts[inst].issues.clone())) {
                    continue;
                }
                let mut nxt = step.clone();
                nxt.env = env;
                nxt.premises.push(Ground::Read(inst));
                nxt.issues.extend(self.insts[inst].issues.iter().cloned());
                if self.match_body(body, i + 1, nxt, f)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        if let Premise::Cond(c) = lit {
            if let Some((n, choices)) = one_of_binding(c) {
                if !step.env.contains(n) {
                    for rhs in choices {
                        let mut nxt = step.clone();
                        let v = match self.eval(rhs, &mut nxt) {
                            Ok(v) => v,
                            Err(EvalErr::Nothing(_)) => continue,
                            Err(EvalErr::Problem(e)) => {
                                nxt.issues.insert(Issue::new("error", "", &[], e));
                                Value::Unknown
                            }
                            Err(k) => return Err(k),
                        };
                        nxt.env.insert(n, v);
                        if self.match_body(body, i + 1, nxt, f)? {
                            return Ok(true);
                        }
                    }
                    return Ok(false);
                }
            }
        }
        let mut step = step;
        let mut failure: Option<String> = None;
        let outcome = self.test(lit, &mut step, &mut failure);
        match outcome {
            Ok(()) => {}
            Err(EvalErr::Nothing(e)) => failure = Some(e),
            Err(EvalErr::Problem(e)) => {
                // Unable to say whether it holds: carry on, with the trouble recorded.
                step.issues.insert(Issue::new("error", "", &[], e));
                if let Premise::Cond(Expr::Cmp("=", left, _)) = lit {
                    if let Expr::Var(n) = &**left {
                        step.env.setdefault(n, Value::Unknown);
                    }
                }
            }
            Err(k) => return Err(k),
        }
        match failure.filter(|r| !r.is_empty()) {
            Some(reason) => f(self, step, Some(reason)),
            None => self.match_body(body, i + 1, step, f),
        }
    }

    /// Use the same test for the interview walk and its view of which premises hold.
    pub(crate) fn negative_status(&mut self, lit: &Premise, env: &Env) -> EResult<Status> {
        debug_assert!(matches!(lit, Premise::Not(..)));
        let mut step = Step::new(env.clone());
        let mut failure = None;
        self.test(lit, &mut step, &mut failure)?;
        Ok(if failure.is_some() { OUT } else if step.issues.is_empty() { IN } else { UNDECIDED })
    }

    /// A premise other than an atom, tried in the step: failure says why it does not hold.
    fn test(&mut self, lit: &Premise, step: &mut Step, failure: &mut Option<String>) -> EResult<()> {
        match lit {
            Premise::Judged(atom, wanted) => {
                let resolved = self.resolve_atom_exprs(atom, step)?;
                let mut args = vec![];
                for a in &resolved.args {
                    args.push(self.eval(a, step)?);
                }
                let args: Args = args.into();
                let (got, answer) = self.answer_to(&resolved.pred, &args);
                step.premises.push(Ground::Decision { pred: resolved.pred.clone(), args: args.clone(), wanted: *wanted, answer });
                let valued = !matches!(resolved.value, Expr::Implicit);
                match got {
                    None => {
                        let issue = Issue::new("judgment", &resolved.pred, &args, self.question(&resolved.pred, &args));
                        self.asked.insert(issue.clone());
                        step.issues.insert(issue);
                        if valued {
                            if let Expr::Var(n) = &resolved.value {
                                step.env.setdefault(n, Value::Unknown);
                            }
                        }
                    }
                    Some(got) => {
                        if valued {
                            if !self.unify(&resolved.value, &got, &mut step.env)? {
                                *failure = Some(format!("{} was judged {}", show_key(&resolved.pred, &args, None), show(&got)));
                            }
                        } else if got != Value::Bool(*wanted) {
                            *failure = Some(format!("{} was judged {}", show_key(&resolved.pred, &args, None), show(&got)));
                        }
                    }
                }
            }
            Premise::Cond(c @ (Expr::Either(_) | Expr::Both(_))) => {
                let verdict = self.condition(c, step)?;
                let text = show_expr(c, &step.env.lookup());
                step.premises.push(Ground::Test(text.clone()));
                match verdict {
                    Tri::Unknown => {
                        step.issues.insert(Issue::new("error", "", &[], format!("cannot tell whether {}", text)));
                    }
                    Tri::False => *failure = Some(format!("not {}", text)),
                    Tri::True => {}
                }
            }
            Premise::Not(atom, where_) => {
                let resolved = self.resolve_atom_exprs(atom, step)?;
                let mut hits: Vec<(InstId, bool)> = vec![];
                for (inst, env) in self.lookup(&resolved, &step.env)? {
                    let verdicts = self.verdicts(where_, &env)?;
                    if !verdicts.contains(&Tri::False) {
                        hits.push((inst, verdicts.contains(&Tri::Unknown)));
                    }
                }
                let pattern = self.pattern(&resolved, &step.env)?;
                let sure: Vec<InstId> = hits.iter()
                    .filter(|(i, unsure)| self.insts[*i].final_ == Some(IN) && !unsure).map(|(i, _)| *i).collect();
                let gap = if hits.is_empty() { self.missing_row(&resolved, step)? } else { None };
                let default_yes = if hits.is_empty() && gap.is_none() && !resolved.value.is_wild() {
                    if let Some(def) = self.by_default(&resolved, step)? {
                        match def.premises.last() {
                            Some(Ground::Otherwise { pred, args, value })
                                if !self.verdicts(where_, &def.env)?.contains(&Tri::False) =>
                            {
                                Some(format!("{} (the value otherwise)", show_key(pred, args, Some(value))))
                            }
                            _ => None,
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(g) = gap {
                    *step = g;
                } else if let Some(first) = sure.first() {
                    step.premises.push(Ground::Read(*first));
                    *failure = Some(self.insts[*first].to_string());
                } else if let Some(why) = default_yes {
                    *failure = Some(why);
                } else {
                    for (inst, _) in &hits {
                        let more: Vec<Rc<Issue>> = self.insts[*inst].issues.iter().cloned().collect();
                        step.issues.extend(more);
                    }
                    let lookup = step.env.lookup();
                    let text = where_.iter().map(|w| show_expr(w, &lookup)).collect::<Vec<_>>().join(" and ");
                    let basis = self.absence(&resolved.pred, &pattern)?;
                    match basis {
                        Absence::Open => {
                            step.issues.insert(missing_fact(&resolved.pred, &pattern));
                        }
                        Absence::Stated(id) => step.issues.extend(self.insts[id].issues.iter().cloned()),
                        _ => {}
                    }
                    step.premises.push(Ground::Absent { pred: resolved.pred.clone(), pattern, where_: text, basis });
                }
            }
            Premise::Cond(Expr::Cmp(op, left, right)) => {
                let r = self.eval(right, step)?;
                if let (true, Expr::Var(n)) = (*op == "=", &**left) {
                    if !step.env.contains(n) {
                        step.env.insert(n, r);
                        return Ok(());
                    }
                }
                let l = self.eval(left, step)?;
                let text = format!("{} {} {}", show_side(left, &l), op, show_side(right, &r));
                step.premises.push(Ground::Test(text.clone()));
                if compare(op, &l, &r)? == Tri::False {
                    *failure = Some(format!("not {}", text));
                }
            }
            Premise::Cond(_) | Premise::Atom(_) | Premise::Scoped(..) => unreachable!(),
        }
        Ok(())
    }

    /// The reason no matching row was found. A different value settles a
    /// single key, never an entire list. Defaults do not enumerate keys.
    pub fn absence(&mut self, pred: &str, pattern: &[Option<Value>]) -> EResult<Absence> {
        let Some(decl) = self.program.facts.get(pred)
            .or_else(|| self.program.terms.get(pred).filter(|d| d.stub)) else {
            return Ok(Absence::Derived);
        };
        if let Some(args) = pattern.iter().cloned().collect::<Option<Vec<_>>>() {
            if let Some(&id) = self.tables.get(pred).and_then(|t| t.get(&*args)).and_then(|c| c.holding.first()) {
                return Ok(Absence::Stated(id));
            }
            if decl.otherwise.is_some() {
                return Ok(Absence::Default(self.otherwise_of(pred, &args)?.unwrap()));
            }
        }
        if self.without.predicates.contains(pred) {
            return Ok(Absence::Derived);
        }
        if let Some(id) = self.denial(pred, pattern) {
            return Ok(Absence::Denied(id));
        }
        Ok(if decl.closed { Absence::Closed } else { Absence::Open })
    }

    pub(crate) fn pattern(&mut self, atom: &Atom, env: &Env) -> EResult<Vec<Option<Value>>> {
        atom.args.iter().map(|a| {
            if a.is_wild() || matches!(a, Expr::Var(n) if !env.contains(n)) {
                Ok(None)
            } else {
                self.eval_in(a, env).map(Some)
            }
        }).collect()
    }

    /// The cells that could match: all of them, or fewer where a party, name or date is known.
    pub fn candidates(&mut self, pred: &str, patterns: &[Expr], env: &Env) -> Vec<(Args, Vec<InstId>)> {
        let rows = self.candidate_rows(pred, patterns, env);
        let Some(table) = self.tables.get(pred) else { return vec![] };
        rows.positions(table.len()).map(|i| {
            let (a, c) = table.get_index(i).unwrap();
            (a.clone(), c.holding.clone())
        }).collect()
    }

    /// Where in its table the cells that could match are.
    fn candidate_rows(&mut self, pred: &str, patterns: &[Expr], env: &Env) -> Rows {
        let Some(table) = self.tables.get(pred) else { return Rows::These(vec![]) };
        if self.given.contains_key(pred) && !patterns.iter().any(|p| p.is_wild()) {
            // read with all its arguments, as it always is, it is found by them; it is not
            // indexed, since its table grows as it is read
            let mut args = vec![];
            for p in patterns {
                match self.eval_in(p, env) {
                    Ok(v) => args.push(v),
                    Err(_) => return Rows::All,
                }
            }
            if !args.iter().any(|a| a.is_unknown() || a.is_any()) {
                return Rows::These(self.tables[pred].get_index_of(args.as_slice()).into_iter().collect());
            }
            return Rows::All;
        }
        let mut known: Vec<(usize, Value)> = vec![];
        for (i, p) in patterns.iter().enumerate() {
            let v = match p {
                Expr::Lit(v) => Some(v),
                Expr::Var(n) => env.get(n),
                _ => None,
            };
            if let Some(v @ (Value::Sym(_) | Value::Date(_))) = v {
                known.push((i, v.clone()));
            }
        }
        if known.is_empty() || table.len() < 8 {
            return Rows::All;
        }
        let where_ = (Rc::from(pred), known.iter().map(|(i, _)| *i).collect::<Vec<_>>());
        let index = self.indexes.entry(where_).or_insert_with(|| {
            let mut index: HashMap<Option<Vec<Value>>, Vec<usize>> = HashMap::new();
            for (pos, args) in table.keys().enumerate() {
                let key: Vec<Value> = known.iter().map(|(i, _)| args[*i].clone()).collect();
                // an argument not known yet might turn out to be anything
                let k = if key.iter().any(|v| v.is_unknown() || v.is_any()) { None } else { Some(key) };
                index.entry(k).or_default().push(pos);
            }
            index
        });
        let wanted: Vec<Value> = known.into_iter().map(|(_, v)| v).collect();
        let mut positions: Vec<usize> = index.get(&Some(wanted)).cloned().unwrap_or_default();
        positions.extend(index.get(&None).into_iter().flatten());
        Rows::These(positions)
    }

    /// An expression's value with these bindings.
    fn eval_in(&mut self, e: &Expr, env: &Env) -> EResult<Value> {
        match plain_value(e, env) {
            Some(v) => v,
            None => self.eval(e, &mut Step::new(env.clone())),
        }
    }

    /// Each holding instance that matches an atom, with the bindings it makes.
    pub fn lookup(&mut self, atom: &Atom, env: &Env) -> EResult<Vec<(InstId, Env)>> {
        let program = self.program.clone();
        if let Some(now) = self.now.get(&atom.pred).cloned() {
            let decl = &program.terms[&atom.pred];
            let at = &atom.args[decl.over.unwrap()];
            if !at.is_wild() && !matches!(at, Expr::Var(n) if !env.contains(n)) {
                let when = self.eval_in(at, env)?;
                if !when.is_unknown() && truthy(compare(">", &when, &now))? {
                    return Err(EvalErr::Problem(format!("{} at {} is read at {}: only earlier values may be read",
                        atom.pred, show(&when), show(&now))));
                }
                if !when.is_unknown() && truthy(compare("=", &when, &now))? {
                    self.work_out(&atom.pred)?;
                }
            }
        }
        if let Some(ranges) = program.ranges.get(&atom.pred) {
            let p = &atom.args[ranges.col];
            if !p.is_wild() && !matches!(p, Expr::Var(n) if !env.contains(n)) {
                let v = self.eval_in(p, env)?;
                return self.range_lookup(atom, env, v);
            }
        }
        if self.given.contains_key(&atom.pred) {
            let mut args = vec![];
            let mut known = true;
            for a in &atom.args {
                if a.is_wild() {
                    known = false;
                    break;
                }
                match self.eval_in(a, env) {
                    Ok(v) => args.push(v),
                    Err(EvalErr::Key(_)) => {
                        // asked of with arguments unknown, as the interview may
                        known = false;
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
            if known {
                self.work_out_given(&atom.pred, &args)?;
            }
        }
        let mut hits: Vec<(bool, Vec<Value>, InstId, Env)> = vec![];
        let plain = |e: &Expr| matches!(e, Expr::Lit(_) | Expr::Implicit | Expr::Var(_) | Expr::Wild);
        if atom.args.iter().all(plain) && plain(&atom.value) {
            // Matching needs nothing from the model and so changes none of its tables: the cells
            // are read where they stand.
            let rows = self.candidate_rows(&atom.pred, &atom.args, env);
            if let Some(table) = self.tables.get(&atom.pred) {
                for pos in rows.positions(table.len()) {
                    let (args, cell) = table.get_index(pos).unwrap();
                    let mut bound: Option<Env> = None; // env, until the row binds something
                    let mut all = true;
                    for (p, a) in atom.args.iter().zip(args.iter()) {
                        match meet(p, a, bound.as_ref().unwrap_or(env)).unwrap()? {
                            Some(true) => {}
                            Some(false) => {
                                all = false;
                                break;
                            }
                            None => bound.get_or_insert_with(|| env.clone()).insert(p.var_name().unwrap(), a.clone()),
                        }
                    }
                    if !all {
                        continue;
                    }
                    let bound = bound.as_ref().unwrap_or(env);
                    let yes = Value::Bool(true);
                    for &inst in &cell.holding {
                        let value = self.insts[inst].value.as_ref().unwrap_or(&yes);
                        let with_value = match meet(&atom.value, value, bound).unwrap()? {
                            Some(true) => bound.clone(),
                            Some(false) => continue,
                            None => {
                                let mut with_value = bound.clone();
                                with_value.insert(atom.value.var_name().unwrap(), value.clone());
                                with_value
                            }
                        };
                        let mut key = vec![];
                        for (p, a) in atom.args.iter().zip(args.iter()) {
                            let fill = a.is_any() && !p.is_wild() && !matches!(p, Expr::Var(n) if !env.contains(n));
                            key.push(if fill { plain_value(p, &with_value).unwrap()? } else { a.clone() });
                        }
                        hits.push((args.iter().any(|a| a.is_any()), key, inst, with_value));
                    }
                }
            }
        } else {
            for (args, holding) in self.candidates(&atom.pred, &atom.args, env) {
                let mut bound = env.clone();
                let mut all = true;
                for (p, a) in atom.args.iter().zip(args.iter()) {
                    if !self.unify(p, a, &mut bound)? {
                        all = false;
                        break;
                    }
                }
                if !all {
                    continue;
                }
                for inst in holding {
                    let mut with_value = bound.clone();
                    let value = self.insts[inst].value.clone().unwrap_or(Value::Bool(true));
                    if self.unify(&atom.value, &value, &mut with_value)? {
                        let mut key = vec![];
                        for (p, a) in atom.args.iter().zip(args.iter()) {
                            let fill = a.is_any() && !p.is_wild() && !matches!(p, Expr::Var(n) if !env.contains(n));
                            key.push(if fill { self.eval_in(p, &with_value)? } else { a.clone() });
                        }
                        hits.push((args.iter().any(|a| a.is_any()), key, inst, with_value));
                    }
                }
            }
        }
        // A row for any value of an argument gives way to one for this value.
        if !hits.iter().any(|h| h.0) {
            return Ok(hits.into_iter().map(|(_, _, inst, env)| (inst, env)).collect());
        }
        let exact: HashSet<Vec<Value>> = hits.iter().filter(|h| !h.0).map(|h| h.1.clone()).collect();
        Ok(hits.into_iter().filter(|(wild, key, _, _)| !(*wild && exact.contains(key)))
            .map(|(_, _, inst, env)| (inst, env)).collect())
    }

    /// A table with a column of ranges, read for a value in that column: the rows whose ranges hold
    /// it. Read for a period of days: a row that holds all of it, or rows that between them hold
    /// all of it and give one value; or else a reading, undecided, that says where it changes.
    fn range_lookup(&mut self, atom: &Atom, env: &Env, v: Value) -> EResult<Vec<(InstId, Env)>> {
        let program = self.program.clone();
        let ranges = &program.ranges[&atom.pred];
        let col = ranges.col;
        let mut wild = atom.clone();
        wild.args[col] = Expr::Wild;
        let hits = self.lookup(&wild, env)?;
        if hits.is_empty() {
            return Ok(hits);
        }
        if v.is_unknown() {
            // which row is open, as what it is read for is
            let first = hits[0].clone();
            return Ok(vec![self.straddle(atom, env, &v, &first, None)]);
        }
        let span = match &v {
            Value::Period(p) => Some((p.start()?, p.end()?)),
            Value::Span(a, b) => Some((*a, *b)),
            _ => None,
        };
        let mut fits: Vec<(InstId, Env)> = vec![];
        let mut parts: Vec<(InstId, Env, Option<Date>, Option<Date>)> = vec![];
        for (inst, e) in hits {
            let row = self.insts[inst].rule.and_then(|r| ranges.rows.get(&r));
            match (row, span) {
                (None, _) => {
                    let a = &self.insts[inst].args[col];
                    if a.is_any() || truthy(compare("=", a, &v))? {
                        fits.push((inst, e));
                    }
                }
                (Some(b), None) => {
                    if ranges.within(b, &v)? {
                        fits.push((inst, e));
                    }
                }
                (Some(b), Some((s, end))) => {
                    let Some((first, last)) = ranges.days(b) else {
                        return Err(EvalErr::Problem(format!("{} ranges over {}, not days: it cannot be read for {}",
                            atom.pred, ranges.written(b), show(&v))));
                    };
                    if first.map(|f| f <= s).unwrap_or(true) && last.map(|l| end <= l).unwrap_or(true) {
                        fits.push((inst, e));
                    } else if first.map(|f| f <= end).unwrap_or(true) && last.map(|l| s <= l).unwrap_or(true) {
                        parts.push((inst, e, first, last));
                    }
                }
            }
        }
        let fits = self.prefer_exact(atom, env, col, fits);
        if !fits.is_empty() || parts.is_empty() {
            return Ok(fits);
        }
        let (s, end) = span.unwrap();
        parts.sort_by_key(|p| p.2);
        let mut covered = parts[0].2.map(|f| f <= s).unwrap_or(true);
        let mut reach = parts[0].3;
        for p in &parts[1..] {
            match reach {
                Some(r) if r.plus_days(1).map(|n| p.2.map(|f| f <= n).unwrap_or(true)).unwrap_or(false) => {}
                Some(_) => covered = false,
                None => {}
            }
            reach = match (reach, p.3) {
                (Some(a), Some(b)) => Some(a.max(b)),
                _ => None,
            };
        }
        if let Some(r) = reach {
            covered = covered && end <= r;
        }
        let mut values: Vec<Value> = vec![];
        for p in &parts {
            let x = self.insts[p.0].value.clone().unwrap_or(Value::Bool(true));
            // a row whose value is not encoded is not the same as one whose value is
            let same = |y: &Value| if x.is_unknown() || y.is_unknown() { x.is_unknown() && y.is_unknown() }
                                   else { equal(y, &x) };
            if !values.iter().any(same) {
                values.push(x);
            }
        }
        if covered && values.len() == 1 && parts.iter().all(|p| self.insts[p.0].final_ == Some(IN)) {
            return Ok(vec![(parts[0].0, parts[0].1.clone())]);
        }
        let mut changes: Vec<Date> = vec![];
        for p in &parts {
            if let Some(f) = p.2.filter(|f| s < *f) {
                changes.push(f);
            }
            if let Some(l) = p.3 {
                if l < end {
                    changes.push(l.plus_days(1).map_err(EvalErr::Problem)?);
                }
            }
        }
        changes.sort();
        changes.dedup();
        let on = changes.iter().map(|d| d.to_string()).collect::<Vec<_>>().join(" and ");
        let shown = |x: &Value| if x.is_unknown() { "not encoded".to_string() } else { show(x) };
        let why = if !covered {
            // where no row holds: before the first, between two, after the last
            let mut holes = vec![];
            if let Some(f) = parts[0].2.filter(|f| s < *f) {
                holes.push(format!("none before {}", f));
            }
            let mut reach = parts[0].3;
            for p in &parts[1..] {
                if let (Some(r), Some(f)) = (reach, p.2) {
                    if r.plus_days(1).map(|n| n < f).unwrap_or(false) {
                        holes.push(format!("none from {} to {}", r.plus_days(1).unwrap(), f.plus_days(-1).unwrap()));
                    }
                }
                reach = match (reach, p.3) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    _ => None,
                };
            }
            if let Some(r) = reach.filter(|r| *r < end) {
                holes.push(format!("none after {}", r));
            }
            format!("its rows cover only part of {}: {}", show(&v), holes.join(", "))
        } else if values.len() > 1 {
            format!("it changes on {}: {}", on, values.iter().map(shown).collect::<Vec<_>>().join(", then "))
        } else {
            format!("its rows for {} are not all decided", show(&v))
        };
        let read: Vec<InstId> = parts.iter().map(|p| p.0).collect();
        let first = (parts[0].0, parts[0].1.clone());
        Ok(vec![self.straddle(atom, env, &v, &first, Some((why, read)))])
    }

    /// The undecided reading of a table of ranges for a value its rows do not settle.
    fn straddle(&mut self, atom: &Atom, env: &Env, v: &Value, first: &(InstId, Env),
                why: Option<(String, Vec<InstId>)>) -> (InstId, Env) {
        let col = self.program.ranges[&atom.pred].col;
        let mut args: Vec<Value> = self.insts[first.0].args.to_vec();
        args[col] = v.clone();
        let mut bound = first.1.clone();
        if let Expr::Var(n) = &atom.value {
            if !env.contains(n) {
                bound.insert(n, Value::Unknown);
            }
        }
        let key = key_of(&atom.pred, &args);
        if let Some(&inst) = self.straddles.get(&key) {
            return (inst, bound);
        }
        let mut issues = Issues::new();
        let (reason, premises) = match why {
            Some((why, read)) => {
                for &i in &read {
                    issues.extend(self.insts[i].issues.iter().cloned());
                }
                issues.insert(Issue::new("gap", &atom.pred, &args,
                    format!("not encoded: how {} is read: {}", show_key(&atom.pred, &args, None), why)));
                (why, read.into_iter().map(Ground::Read).collect())
            }
            None => (String::new(), vec![]),
        };
        let inst = self.new_instance(Instance {
            pred: atom.pred.clone(), args: args.into(), value: Some(Value::Unknown), rule: None, status: UNDECIDED,
            premises, issues, reason, env: Env::default(), due: None, event: None, defeated_by: None,
            final_: Some(UNDECIDED), given: false,
        });
        self.straddles.insert(key, inst);
        (inst, bound)
    }

    /// Rows for any value of an argument give way to rows for the value read.
    fn prefer_exact(&mut self, atom: &Atom, env: &Env, col: usize, hits: Vec<(InstId, Env)>) -> Vec<(InstId, Env)> {
        let mut keyed: Vec<(bool, Vec<Value>, InstId, Env)> = vec![];
        for (inst, e) in hits {
            let mut wild = false;
            let mut key = vec![];
            let row = self.insts[inst].args.clone();
            for (i, (p, a)) in atom.args.iter().zip(row.iter()).enumerate() {
                if i == col {
                    continue;
                }
                if a.is_any() {
                    wild = true;
                    let open = p.is_wild() || matches!(p, Expr::Var(n) if !env.contains(n));
                    key.push(if open { Value::Any } else { self.eval_in(p, &e).unwrap_or(Value::Any) });
                } else {
                    key.push(a.clone());
                }
            }
            keyed.push((wild, key, inst, e));
        }
        let exact: HashSet<Vec<Value>> = keyed.iter().filter(|k| !k.0).map(|k| k.1.clone()).collect();
        keyed.into_iter().filter(|(wild, key, _, _)| !(*wild && exact.contains(key)))
            .map(|(_, _, inst, e)| (inst, e)).collect()
    }

    /// The value a fact, term, or table takes otherwise, for these arguments, if it gives one.
    pub fn otherwise_of(&mut self, pred: &str, args: &[Value]) -> EResult<Option<Value>> {
        let program = self.program.clone();
        let Some((atom, e)) = program.otherwise_expr(pred) else { return Ok(None) };
        let mut env = Env::default();
        for (p, a) in atom.args.iter().zip(args) {
            if let Some(name) = p.var_name() {
                env.insert(name, a.clone());
            }
        }
        Ok(Some(self.eval(e, &mut Step::new(env))?))
    }

    /// Whether anything holds for these arguments, whatever its value.
    pub fn holds_any(&mut self, pred: &Rc<str>, args: &[Value]) -> EResult<bool> {
        let any = Atom { pred: pred.clone(), args: args.iter().cloned().map(Expr::Lit).collect(), value: Expr::Wild };
        Ok(!self.lookup(&any, &Env::default())?.is_empty())
    }

    /// Where nothing holds for an atom whose arguments are all given, and its declaration or table
    /// takes a value otherwise: the step with that value read.
    pub fn by_default(&mut self, atom: &Atom, step: &Step) -> EResult<Option<Step>> {
        let has = self.program.otherwise_expr(&atom.pred).is_some();
        if !has || atom.args.iter().any(|a| a.is_wild()) || atom.value.is_wild() {
            return Ok(None);
        }
        let mut nxt = step.clone();
        let mut args = vec![];
        for a in &atom.args {
            match self.eval(a, &mut nxt) {
                Ok(v) => args.push(v),
                Err(EvalErr::Key(_)) | Err(EvalErr::Nothing(_)) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        if args.iter().any(|a| a.is_any()) {
            return Ok(None);
        }
        let value = if args.iter().any(|a| a.is_unknown()) {
            Value::Unknown // what it is for is open, and so is what is said of it
        } else {
            if self.holds_any(&atom.pred, &args)? {
                return Ok(None);
            }
            let v = self.otherwise_of(&atom.pred, &args)?.unwrap();
            nxt.premises.push(Ground::Otherwise { pred: atom.pred.clone(), args: args.into(), value: v.clone() });
            v
        };
        if !self.unify(&atom.value, &value, &mut nxt.env)? {
            return Ok(None);
        }
        Ok(Some(nxt))
    }

    fn unstated(&mut self, pred: &Rc<str>, args: &[Value], step: &mut Step) -> EResult<bool> {
        if self.program.facts.contains_key(pred) && !args.iter().any(|a| a.is_unknown() || a.is_any()) {
            let pattern: Vec<_> = args.iter().cloned().map(Some).collect();
            if self.absence(pred, &pattern)? == Absence::Open {
                step.issues.insert(missing_fact(pred, &pattern));
                step.premises.push(Ground::Unstated { pred: pred.clone(), args: args.into() });
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Where a table whose law is not encoded beyond its rows has none for the key: a gap.
    fn missing_row(&mut self, atom: &Atom, step: &mut Step) -> EResult<Option<Step>> {
        let Some(gloss) = self.program.gap_tables.get(&atom.pred).cloned() else { return Ok(None) };
        if atom.args.iter().any(|a| a.is_wild()) {
            return Ok(None);
        }
        let mut args = vec![];
        for a in &atom.args {
            match self.eval(a, step) {
                Ok(v) => args.push(v),
                Err(EvalErr::Key(_)) | Err(EvalErr::Problem(_)) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        if args.iter().any(|a| a.is_unknown()) {
            return Ok(None);
        }
        if self.program.ranges.contains_key(&atom.pred) {
            if self.holds_any(&atom.pred, &args)? {
                return Ok(None);
            }
        } else if self.cell_try(&atom.pred, &args)?.is_some() {
            return Ok(None);
        }
        let mut nxt = step.clone();
        nxt.issues.insert(gap(&atom.pred, &args, &gloss));
        if let Expr::Var(n) = &atom.value {
            nxt.env.setdefault(n, Value::Unknown);
        }
        nxt.premises.push(Ground::Missing { pred: atom.pred.clone(), args: args.into() });
        Ok(Some(nxt))
    }

    pub fn unify(&mut self, pattern: &Expr, value: &Value, env: &mut Env) -> EResult<bool> {
        match meet(pattern, value, env) {
            Some(Ok(None)) => {
                env.insert(pattern.var_name().unwrap(), value.clone());
                Ok(true)
            }
            Some(met) => met.map(|holds| holds.unwrap()),
            None => {
                let wanted = self.eval(pattern, &mut Step::new(env.clone()))?;
                agree(&wanted, value)
            }
        }
    }

    pub fn eval(&mut self, e: &Expr, step: &mut Step) -> EResult<Value> {
        match e {
            Expr::Lit(v) => Ok(v.clone()),
            Expr::Implicit => Ok(Value::Bool(true)),
            Expr::Var(n) => step.env.get(n).cloned().ok_or_else(|| EvalErr::Key(n.to_string())),
            Expr::Bin(op, l, r) => {
                let a = self.eval(l, step)?;
                let b = self.eval(r, step)?;
                Ok(arith(op, &a, &b)?)
            }
            Expr::Call(f, args) => {
                let mut values = vec![];
                for a in args {
                    values.push(self.eval(a, step)?);
                }
                Ok(call(f, &values)?)
            }
            Expr::Sum(s) => self.sum(s, step),
            Expr::AggList(kind, items) => self.agg_list(kind, items, step),
            Expr::Lookup(p, a) => self.value_of_term(p, a, step),
            _ => Err(EvalErr::Problem("_ has no value".into())),
        }
    }

    /// Aggregate over an explicit list of optional expressions, skipping any that have no value.
    fn agg_list(&mut self, kind: &'static str, items: &[Expr], step: &mut Step) -> EResult<Value> {
        let mut values = vec![];
        let mut unsure = false;
        for item in items {
            let mut sub = Step::new(step.env.clone());
            match self.eval(item, &mut sub) {
                Ok(v) => {
                    step.premises.extend(sub.premises);
                    step.issues.extend(sub.issues);
                    if v.is_unknown() {
                        unsure = true;
                    } else {
                        values.push(v);
                    }
                }
                Err(EvalErr::Nothing(_)) => {}
                Err(e) => return Err(e),
            }
        }
        if unsure {
            return Ok(Value::Unknown);
        }
        aggregate(kind, &values, &[], "list")
    }

    /// A term's value, read in an expression. With none, what reads it does not hold.
    fn value_of_term(&mut self, pred: &Rc<str>, args: &[Expr], step: &mut Step) -> EResult<Value> {
        let mut values = vec![];
        for a in args {
            values.push(self.eval(a, step)?);
        }
        if values.iter().any(|v| v.is_unknown()) {
            return Ok(Value::Unknown);
        }
        let atom = Atom { pred: pred.clone(), args: values.iter().cloned().map(Expr::Lit).collect(), value: Expr::Wild };
        let hits = self.lookup(&atom, &step.env)?;
        if let Some((inst, _)) = hits.iter().find(|(i, _)| self.insts[*i].final_ == Some(IN)) {
            step.premises.push(Ground::Read(*inst));
            return Ok(self.insts[*inst].value.clone().unwrap());
        }
        if !hits.is_empty() {
            step.premises.push(Ground::Read(hits[0].0));
            for (inst, _) in &hits {
                let more: Vec<Rc<Issue>> = self.insts[*inst].issues.iter().cloned().collect();
                step.issues.extend(more);
            }
            return Ok(Value::Unknown);
        }
        if let Some(v) = self.otherwise_of(pred, &values)? {
            step.premises.push(Ground::Otherwise { pred: pred.clone(), args: values.into(), value: v.clone() });
            return Ok(v);
        }
        if self.unstated(pred, &values, step)? {
            return Ok(Value::Unknown);
        }
        if let Some(gloss) = self.program.gap_tables.get(pred).cloned() {
            step.issues.insert(gap(pred, &values, &gloss));
            step.premises.push(Ground::Missing { pred: pred.clone(), args: values.into() });
            return Ok(Value::Unknown);
        }
        Err(EvalErr::Nothing(format!("{} has no value", show_key(pred, &values, None))))
    }

    /// Whether a condition holds. A comparison that reads a term with no value does not hold.
    pub fn condition(&mut self, c: &Expr, step: &mut Step) -> EResult<Tri> {
        match c {
            Expr::Either(options) => {
                let mut verdicts = vec![];
                for o in options {
                    verdicts.push(self.condition(o, step)?);
                }
                Ok(if verdicts.contains(&Tri::True) { Tri::True }
                   else if verdicts.contains(&Tri::Unknown) { Tri::Unknown } else { Tri::False })
            }
            Expr::Both(parts) => {
                let mut verdicts = vec![];
                for p in parts {
                    verdicts.push(self.condition(p, step)?);
                }
                Ok(if verdicts.contains(&Tri::False) { Tri::False }
                   else if verdicts.contains(&Tri::Unknown) { Tri::Unknown } else { Tri::True })
            }
            Expr::Cmp(op, left, right) => {
                let sides = (|| -> EResult<(Value, Value)> {
                    let r = self.eval(right, step)?;
                    let l = self.eval(left, step)?;
                    Ok((l, r))
                })();
                match sides {
                    Ok((l, r)) => Ok(compare(op, &l, &r)?),
                    Err(EvalErr::Nothing(_)) => Ok(Tri::False),
                    Err(e) => Err(e),
                }
            }
            _ => Err(EvalErr::Problem("_ has no value".into())),
        }
    }

    pub fn verdicts(&mut self, where_: &[Expr], env: &Env) -> EResult<Vec<Tri>> {
        let mut out = vec![];
        if where_.is_empty() {
            return Ok(out);
        }
        let mut step = Step::new(env.clone()); // what it records is not kept
        for c in where_ {
            out.push(self.condition(c, &mut step)?);
        }
        Ok(out)
    }

    /// Aggregates count recorded rows. Keep any attestation that the rows
    /// are complete as evidence alongside the individual entries.
    pub(crate) fn completion(&mut self, atom: &Atom, env: &Env) -> EResult<Option<usize>> {
        if !self.denials.contains_key(&atom.pred) {
            return Ok(None);
        }
        let pattern = self.pattern(atom, env)?;
        Ok(self.denial(&atom.pred, &pattern))
    }

    fn sum(&mut self, e: &Agg, step: &mut Step) -> EResult<Value> {
        let at = match &e.at {
            Some(x) => Some(self.eval(x, step)?),
            None => None,
        };
        let mut insts = vec![];
        let mut unsure = false;
        let mut keys = vec![];
        for (inst, env) in self.lookup(&e.atom, &step.env)? {
            let verdicts = self.verdicts(&e.where_, &env)?;
            if verdicts.contains(&Tri::False) {
                continue;
            }
            insts.push(inst);
            if self.insts[inst].final_ == Some(UNDECIDED) || verdicts.contains(&Tri::Unknown) {
                unsure = true;
                let more: Vec<Rc<Issue>> = self.insts[inst].issues.iter().cloned().collect();
                step.issues.extend(more);
            }
            if e.by.is_some() {
                keys.push(self.eval(e.by.as_ref().unwrap(), &mut Step::new(env))?);
            }
        }
        let mut parts = vec![];
        let total = if unsure {
            Ok(Value::Unknown)
        } else {
            let values: Vec<Value> = insts.iter().map(|i| self.insts[*i].value.clone().unwrap()).collect();
            match &at {
                Some(at) => marginal(&values, &keys, at).map(|(v, p)| {
                    parts = p;
                    v
                }),
                None => aggregate(e.kind, &values, &keys, &e.atom.pred),
            }
        };
        step.premises.push(Ground::Total { pred: e.atom.pred.clone(), insts, value: total.as_ref().ok().cloned(),
            kind: e.kind, parts, completion: self.completion(&e.atom, &step.env)? });
        total
    }

    // ---- deciding between rules that speak about the same key

    fn settle(&mut self, pred: &str, args: &Args, instances: Vec<InstId>) -> Cell {
        let cell = self.decide(pred, args, instances);
        // An exact denial disputes a stated value. A list closure never disputes
        // the members already reported.
        if self.denials.get(pred).is_some_and(|ids| ids.iter().any(|&id| {
            self.program.denials[id].atom.args.iter().map(|a| a.lit_value().unwrap()).eq(args.iter())
        })) {
            let issue = Issue::new("disputed", pred, args, format!("{}: both stated and denied", show_key(pred, args, None)));
            for &i in &cell.holding {
                self.insts[i].final_ = Some(UNDECIDED);
                self.insts[i].issues.insert(issue.clone());
            }
        }
        if let Some(forced) = self.forced.get(&key_of(pred, args)).cloned() {
            if !forced.is_empty() {
                for &i in &cell.holding {
                    self.insts[i].final_ = Some(UNDECIDED);
                    self.insts[i].issues.extend(forced.iter().cloned());
                }
            }
        }
        cell
    }

    fn decide_one(&mut self, inst: InstId, instances: &[InstId]) -> Status {
        if let Some(f) = self.insts[inst].final_ {
            return f;
        }
        if self.insts[inst].status == OUT {
            self.insts[inst].final_ = Some(OUT);
            return OUT;
        }
        let mut maybe = false;
        if let Some(rule) = self.insts[inst].rule {
            let label = self.program.rules[rule].label.clone();
            for &j in instances {
                let Some(jr) = self.insts[j].rule else { continue };
                if !self.program.rules[jr].targets.contains(&label) {
                    continue;
                }
                let verdict = self.decide_one(j, instances);
                if verdict == IN {
                    self.insts[inst].final_ = Some(DEFEATED);
                    self.insts[inst].defeated_by = Some(j);
                    return DEFEATED;
                }
                if verdict == UNDECIDED {
                    maybe = true;
                    let more: Vec<Rc<Issue>> = self.insts[j].issues.iter().cloned().collect();
                    self.insts[inst].issues.extend(more);
                }
            }
        }
        let f = if maybe || self.insts[inst].status == UNDECIDED { UNDECIDED } else { IN };
        self.insts[inst].final_ = Some(f);
        f
    }

    fn decide(&mut self, pred: &str, args: &Args, instances: Vec<InstId>) -> Cell {
        for &inst in &instances {
            self.decide_one(inst, &instances);
        }
        let sure: Vec<InstId> = instances.iter().copied()
            .filter(|i| self.insts[*i].final_ == Some(IN) && self.insts[*i].value.is_some()).collect();
        let mut perhaps: Vec<InstId> = instances.iter().copied()
            .filter(|i| self.insts[*i].final_ == Some(UNDECIDED) && self.insts[*i].value.is_some()).collect();
        let mut values: Vec<Value> = vec![];
        for &i in &sure {
            let v = self.insts[i].value.clone().unwrap();
            if !values.iter().any(|x| equal(x, &v)) {
                values.push(v);
            }
        }
        if values.len() > 1 {
            let kind = if sure.iter().all(|i| self.insts[*i].rule.is_none()) { "disputed" } else { "conflict" };
            let says: Vec<String> = sure.iter()
                .map(|i| format!("{} {}", show(self.insts[*i].value.as_ref().unwrap()), self.said_by(*i))).collect();
            let issue = Issue::new(kind, pred, args, format!("{}: {}", show_key(pred, args, None), says.join("; ")));
            // No judgment can cure a conflict, so the conflict is all there is to report.
            let mut holding = sure.clone();
            holding.extend(perhaps);
            for &i in &holding {
                self.insts[i].final_ = Some(UNDECIDED);
                self.insts[i].issues = [issue.clone()].into_iter().collect();
            }
            return Cell { instances, holding };
        }
        if !sure.is_empty() {
            let rivals: Vec<InstId> = perhaps.iter().copied().filter(|i| {
                let v = self.insts[*i].value.as_ref().unwrap();
                v.is_unknown() || !equal(v, &values[0])
            }).collect();
            if rivals.is_empty() {
                return Cell { instances, holding: sure[..1].to_vec() };
            }
            perhaps = sure;
            perhaps.extend(rivals);
        }
        if perhaps.is_empty() {
            let disapplied = instances.iter().copied().find(|i| {
                self.insts[*i].final_ == Some(IN)
                    && self.insts[*i].rule.map(|r| self.program.rules[r].head.is_none()).unwrap_or(false)
            });
            if let Some(d) = disapplied {
                if let Ok(Some(v)) = self.otherwise_of(pred, args) {
                    let mut instances = instances;
                    let inst = self.new_instance(Instance {
                        pred: pred.into(), args: args.clone(), value: Some(v), rule: None, status: IN,
                        premises: vec![Ground::Read(d)], issues: Issues::new(),
                        reason: "set aside: the value otherwise".into(), env: Env::default(), due: None,
                        event: None, defeated_by: None, final_: Some(IN), given: false,
                    });
                    instances.push(inst);
                    return Cell { instances, holding: vec![inst] };
                }
            }
        }
        // Whether any one candidate stands turns on its rivals too, so all share the issues.
        let mut issues = Issues::new();
        for &i in &perhaps {
            issues.extend(self.insts[i].issues.iter().cloned());
        }
        for &i in &perhaps {
            self.insts[i].final_ = Some(UNDECIDED);
            self.insts[i].issues = issues.clone();
        }
        Cell { instances, holding: perhaps }
    }

    // ---- contradictions

    /// (key, Violation) for each way a contradiction's premises are, or may be, all so.
    fn contradicted(&mut self, plan: Option<&ScopePlan>) -> EResult<Vec<((usize, Vec<(Rc<str>, String)>), Violation)>> {
        let program = self.program.clone();
        let mut out = vec![];
        for (n, c) in program.contradictions.iter().enumerate() {
            if plan.is_some_and(|p| !p.contradictions.contains(&n)) {
                continue;
            }
            self.match_body(&c.body, 0, Step::default(), &mut |m, step, failed| {
                // An unanswered question is not evidence for a contradiction.
                if failed.is_some() || step.issues.iter().any(|i| i.kind == "missing") {
                    return Ok(false);
                }
                let mut names: Vec<Rc<str>> = step.env.names().cloned().collect();
                names.sort();
                let args: Vec<Value> = names.iter().map(|k| step.env.get(k).unwrap().clone()).collect();
                let read = reads(&step.premises);
                let said = read.iter().map(|i| m.insts[*i].to_string()).collect::<Vec<_>>().join(" and ");
                let about = if c.gloss.is_empty() { c.label.to_string() } else { format!("{}: {}", c.label, c.gloss) };
                let every = match read.len() {
                    1 => "",
                    2 => " both",
                    _ => " all",
                };
                let text = if !step.issues.is_empty() {
                    format!("{} may{} be so, which cannot be ({})", said, every, about)
                } else {
                    format!("{} cannot{} be so ({})", said, every, about)
                };
                let issue = Issue::new("inconsistent", &c.label, &args, text);
                let mut issues = step.issues.clone();
                issues.insert(issue.clone());
                let key = (n, names.iter().cloned().zip(args.iter().map(show)).collect());
                out.push((key, Violation { contradiction: n, premises: step.premises, issue, issues }));
                Ok(false)
            })?;
        }
        Ok(out)
    }

    /// Whether pred(args) could be so only in contradiction with what is established.
    pub fn ruled_out(&mut self, pred: &str, args: &[Value]) -> bool {
        let program = self.program.clone();
        for c in &program.contradictions {
            for (j, lit) in c.body.iter().enumerate() {
                let Premise::Atom(lit) = lit else { continue };
                if &*lit.pred != pred || !matches!(lit.value, Expr::Implicit | Expr::Wild) {
                    continue; // one value of several is not all of them
                }
                let attempt = (|| -> EResult<bool> {
                    let mut env = Env::default();
                    for (p, a) in lit.args.iter().zip(args) {
                        if !self.unify(p, a, &mut env)? {
                            return Ok(false);
                        }
                    }
                    if !args_variables(&lit.args).iter().all(|v| env.contains(v)) {
                        return Ok(false);
                    }
                    let mut rest: Vec<Premise> = c.body[..j].to_vec();
                    rest.extend(c.body[j + 1..].iter().cloned());
                    let mut found = false;
                    self.match_body(&rest, 0, Step::new(env), &mut |_, step, failed| {
                        if failed.is_none() && step.issues.is_empty() {
                            found = true;
                            return Ok(true);
                        }
                        Ok(false)
                    })?;
                    Ok(found)
                })();
                if let Ok(true) = attempt {
                    return true;
                }
            }
        }
        false
    }

    pub fn said_by(&self, inst: InstId) -> String {
        let i = &self.insts[inst];
        if let Some(r) = i.rule {
            return format!("by {}", self.program.rules[r].label);
        }
        let Some(e) = i.event.as_ref() else { return "as the table's rows are read".into() };
        if e.attested.is_empty() {
            return "as assumed".into();
        }
        let who: Vec<String> = e.attested.iter()
            .map(|(w, how)| if how.is_empty() { show(w) } else { format!("{} ({})", show(w), how) }).collect();
        format!("according to {}", who.join(", "))
    }

    // ---- the state of the system

    pub fn obligations(&self) -> Vec<(Args, Cell)> {
        let mut out: Vec<(Args, Cell)> = self.tables.get("owes").map(|t| {
            t.iter().filter(|(_, c)| !c.holding.is_empty()).map(|(k, c)| (k.clone(), c.clone())).collect()
        }).unwrap_or_default();
        out.sort_by_cached_key(|(k, _)| k.iter().map(show).collect::<Vec<_>>());
        out
    }

    /// What anything at all that is undecided turns on, whether or not it is owed.
    pub fn all_issues(&self) -> Issues {
        let mut out = Issues::new();
        for table in self.tables.values() {
            for cell in table.values() {
                if self.undecided(cell) {
                    out.extend(self.cell_issues(cell));
                }
            }
        }
        out
    }

    /// What has to be answered before every obligation is settled.
    pub fn open_issues(&self) -> Vec<Rc<Issue>> {
        let mut found = Issues::new();
        for pred in ["owes", "outstanding"] {
            if let Some(table) = self.tables.get(pred) {
                for cell in table.values() {
                    if self.undecided(cell) {
                        found.extend(self.cell_issues(cell));
                    }
                }
            }
        }
        let mut out: Vec<Rc<Issue>> = found.into_iter().collect();
        out.sort_by_cached_key(|i| (i.kind, i.pred.clone(), i.args.iter().map(show).collect::<Vec<_>>(), i.text.clone()));
        out
    }
}

fn le(a: &Value, b: &Value) -> EResult<bool> {
    truthy(compare("<=", a, b))
}

fn show_side(expr: &Expr, value: &Value) -> String {
    let text = if value.is_unknown() { "?".to_string() } else { show(value) };
    match expr {
        Expr::Var(n) => format!("{} {}", n, text),
        _ => text,
    }
}
