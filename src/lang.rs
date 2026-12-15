//! The language: syntax tree, parser, and the checks made before anything is run.
//!
//! A file is a sequence of blocks. A block starts at the left margin with a keyword, and its
//! indented lines belong to it. `#` starts a comment.

use crate::date::Date;
use crate::num::Num;
use crate::types::{parse_type, Type};
use crate::values::{arith, call, compare, function_arity, show, Qty, Tri, Unit, Value, ValueProblem};
use crate::where_::{Said, Where};
use crate::{cite, fs, names, project, text};
use indexmap::IndexMap;
use regex::Regex;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub use crate::check::*;

/// An error in what is written: at a place, or of nowhere in particular.
#[derive(Clone, Debug, PartialEq)]
pub struct LangError {
    pub where_: Option<Where>,
    pub text: String,
    full: String,
}

impl LangError {
    pub fn at(place: &Where, text: impl Into<String>) -> LangError {
        let text = text.into();
        LangError { where_: Some(place.clone()), full: format!("{}: {}", place, text), text }
    }

    pub fn plain(text: impl Into<String>) -> LangError {
        let text = text.into();
        LangError { where_: None, full: text.clone(), text }
    }

    pub fn as_str(&self) -> &str {
        &self.full
    }
}

impl fmt::Display for LangError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.full)
    }
}

impl std::error::Error for LangError {}

pub type LResult<T> = Result<T, LangError>;

// ---------------------------------------------------------------- syntax tree

/// What an aggregate is over: sum (0 of nothing), min, max, count, or latest by an expression.
#[derive(Clone, Debug, PartialEq)]
pub struct Agg {
    pub atom: Atom,
    pub where_: Vec<Expr>,
    pub kind: &'static str,
    /// latest of ... by KEY; marginal of ... by THRESHOLD at AMOUNT
    pub by: Option<Expr>,
    /// marginal of ... at AMOUNT: what the rates are applied to, a slice at a time
    pub at: Option<Expr>,
}

#[derive(Clone, Debug)]
pub enum Expr {
    Var(Rc<str>),
    Wild,
    Lit(Value),
    /// The value of an atom written without one: Lit(yes), told apart from it.
    Implicit,
    /// There is law here that nobody has written down yet.
    Unencoded,
    Bin(&'static str, Box<Expr>, Box<Expr>),
    Call(Rc<str>, Vec<Expr>),
    /// A term's value, read in an expression.
    Lookup(Rc<str>, Vec<Expr>),
    Sum(Rc<Agg>),
    /// Aggregate over an explicit list of optional expressions: `min of (a(X), b(X))`.
    AggList(&'static str, Vec<Expr>),
    Cmp(&'static str, Box<Expr>, Box<Expr>),
    /// Conditions joined by `or`.
    Either(Vec<Expr>),
    /// Conditions joined by `and`.
    Both(Vec<Expr>),
}

impl PartialEq for Expr {
    fn eq(&self, o: &Expr) -> bool {
        use Expr::*;
        match (self, o) {
            (Var(a), Var(b)) => a == b,
            (Wild, Wild) | (Unencoded, Unencoded) | (Implicit, Implicit) => true,
            (Lit(a), Lit(b)) => a == b,
            (Implicit, Lit(v)) | (Lit(v), Implicit) => *v == Value::Bool(true),
            (Bin(p, a, b), Bin(q, c, d)) | (Cmp(p, a, b), Cmp(q, c, d)) => p == q && a == c && b == d,
            (Call(f, a), Call(g, b)) | (Lookup(f, a), Lookup(g, b)) => f == g && a == b,
            (Sum(a), Sum(b)) => a == b,
            (AggList(k, a), AggList(l, b)) => k == l && a == b,
            (Either(a), Either(b)) | (Both(a), Both(b)) => a == b,
            _ => false,
        }
    }
}

impl Expr {
    pub fn lit(v: Value) -> Expr {
        Expr::Lit(v)
    }

    pub fn var(name: &str) -> Expr {
        Expr::Var(name.into())
    }

    pub fn is_wild(&self) -> bool {
        matches!(self, Expr::Wild)
    }

    pub fn var_name(&self) -> Option<&Rc<str>> {
        if let Expr::Var(n) = self { Some(n) } else { None }
    }

    pub fn lit_value(&self) -> Option<&Value> {
        match self {
            Expr::Lit(v) => Some(v),
            _ => None,
        }
    }
}

/// p(args) = value. Written without a value: yes, or, as a premise about something that has
/// values, that it has one (Implicit, replaced once the program is known).
#[derive(Clone, Debug, PartialEq)]
pub struct Atom {
    pub pred: Rc<str>,
    pub args: Vec<Expr>,
    pub value: Expr,
}

impl Atom {
    pub fn new(pred: &str, args: Vec<Expr>) -> Atom {
        Atom { pred: pred.into(), args, value: Expr::Implicit }
    }

    pub fn valued(pred: Rc<str>, args: Vec<Expr>, value: Expr) -> Atom {
        Atom { pred, args, value }
    }
}

/// A scoped read suspends labels or whole predicates, and can replace individual keys.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Exclusions {
    pub rules: BTreeSet<Rc<str>>,
    pub predicates: BTreeSet<Rc<str>>,
}

impl Exclusions {
    pub fn excludes(&self, rule: &Rule) -> bool {
        self.rules.contains(&rule.label) || self.predicates.contains(&rule.key.pred)
    }

    pub fn including(&self, other: &Self) -> Self {
        Self { rules: &self.rules | &other.rules, predicates: &self.predicates | &other.predicates }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Scope<T> {
    pub without: Exclusions,
    pub assuming: Vec<T>,
}

/// A premise of a rule.
#[derive(Clone, Debug, PartialEq)]
pub enum Premise {
    Atom(Atom),
    Scoped(Atom, Box<Scope<Atom>>),
    /// not p(...) [where condition]: with conditions, unbound variables are the negation's own.
    Not(Atom, Vec<Expr>),
    Judged(Atom, bool),
    /// A comparison, or comparisons joined by and and or.
    Cond(Expr),
}

/// Where a row of a table with a column of ranges holds: from its start (or above it), to the next
/// row's start or the end it gives.
#[derive(Clone, Debug)]
pub struct Bounds {
    /// None for a row that holds for all before its end, written `..B`
    pub start: Option<Value>,
    /// the end, and whether it is itself within
    pub end: Option<(Value, bool)>,
}

/// A table's column of ranges: which it is, whether a row starts above its value (`above Col`) or
/// at it (`from Col`), and where each row (each rule, by its index) holds.
#[derive(Clone, Debug, Default)]
pub struct Ranges {
    pub col: usize,
    pub above: bool,
    pub rows: HashMap<usize, Bounds>,
}

impl Ranges {
    /// Whether a value is within a row's range: Some(true) if it is, Some(false) if not.
    pub fn within(&self, b: &Bounds, v: &Value) -> Result<bool, crate::values::ValueProblem> {
        let after = match &b.start {
            None => true,
            Some(start) => compare(if self.above { ">" } else { ">=" }, v, start)? == Tri::True,
        };
        let before = match &b.end {
            None => true,
            Some((end, inclusive)) => compare(if *inclusive { "<=" } else { "<" }, v, end)? == Tri::True,
        };
        Ok(after && before)
    }

    /// The first and last days a row of dates holds, either None if it runs on that way.
    pub fn days(&self, b: &Bounds) -> Option<(Option<Date>, Option<Date>)> {
        let first = match &b.start {
            None => None,
            Some(Value::Date(s)) => Some(if self.above { s.plus_days(1).ok()? } else { *s }),
            Some(_) => return None,
        };
        let last = match &b.end {
            None => None,
            Some((Value::Date(e), true)) => Some(*e),
            Some((Value::Date(e), false)) => Some(e.plus_days(-1).ok()?),
            Some(_) => return None,
        };
        if first.is_none() && last.is_none() {
            return None;
        }
        Some((first, last))
    }

    /// The range a row holds for, as its cell is written: `2024-07-01`, `..2024-06-30`, `$0..$9,999`,
    /// `above $10,000`.
    pub fn written(&self, b: &Bounds) -> String {
        let start = b.start.as_ref().map(show).unwrap_or_default();
        let above = if self.above && b.start.is_some() { "above " } else { "" };
        match &b.end {
            Some((e, true)) => format!("{}{}..{}", above, start, show(e)),
            _ => format!("{}{}", above, start),
        }
    }
}

/// One of the declarations: a fact, a term (or stub), or a judgment.
#[derive(Clone, Debug)]
pub struct Decl {
    pub atom: Atom,
    pub gloss: String,
    pub where_: Where,
    pub types: Vec<Option<Type>>, // a type or none for each argument, or empty
    pub value_type: Option<Type>,
    pub asks: String,      // how to ask for it, in words, with {Arg} where an argument goes
    pub asks_none: String, // and what answering none means, in words
    /// `asks each`: asked for once as a list of items, each argument with a choice of values (a
    /// kind of income) left for the answer to name, however many of its values the rules read
    pub asks_each: bool,
    // a fact
    pub attesters: Vec<Expr>,
    /// where the law that works it out is written, for a fact that stands in for it until that law
    /// is encoded, as written: `defined in 1222(6), CFR26 1.101-4`
    pub defined_in: String,
    /// and each place of it, as a cite with no words
    pub defined_at: Vec<Cite>,
    /// `cites`: the places the words of its declaration, or its gloss, are in
    pub cites: Vec<Cite>,
    /// `otherwise V`: the value read where the arguments are all given and nothing is stated or
    /// concluded for them. An existence check or an aggregate sees only recorded rows.
    pub otherwise: Option<Expr>,
    /// `otherwise absent`: the record is complete, with no synthetic value.
    pub closed: bool,
    // a term
    pub over: Option<usize>,
    pub given: bool,
    pub stub: bool,
    // a judgment
    pub question: String,
    pub answered_by: Expr,
    pub open_to: Expr,
    pub settled_by: Expr,
}

impl Decl {
    fn new(atom: Atom, where_: Where, types: Vec<Option<Type>>, value_type: Option<Type>) -> Decl {
        Decl {
            atom, gloss: String::new(), where_, types, value_type, asks: String::new(), asks_none: String::new(), asks_each: false,
            attesters: vec![], defined_in: String::new(), defined_at: vec![], cites: vec![], otherwise: None, closed: false, over: None, given: false, stub: false, question: String::new(),
            answered_by: Expr::Wild, open_to: Expr::Wild, settled_by: Expr::Wild,
        }
    }

    /// A judgment answered with a value, not yes or no.
    pub fn asks_value(&self) -> bool {
        matches!(self.atom.value, Expr::Var(_))
    }

    pub fn type_of(&self, i: usize) -> Option<&Type> {
        self.types.get(i).and_then(|t| t.as_ref())
    }
}

/// Words a rule takes from the text it encodes, and the place they are found.
#[derive(Clone, Debug)]
pub struct Cite {
    /// the document it names, with an edition after an `@`: `USC26`, `RCW@2023`; or "", for the
    /// documents of the file it is written in
    pub document: String,
    /// the place in it, or, with no document, a place or a label as the file's labels are read;
    /// "" with a document is the document as a whole
    pub place: String,
    pub words: String,
    pub ruleset: usize,
    pub where_: Where,
}

impl Cite {
    /// Where the place is published, opening at the words in a browser that can find them.
    pub fn url(&self, program: &Program) -> String {
        let url = program.cite_place(self).map(|p| p.url()).unwrap_or_default();
        if url.is_empty() || self.words.is_empty() {
            return url;
        }
        format!("{}{}:~:text={}", url, if url.contains('#') { "" } else { "#" },
            quote(&self.words).replace('-', "%2D"))
    }
}

/// Text as it goes in an address: all but letters, digits and _.-~ written as %XX.
pub fn quote(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"_.-~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub label: Rc<str>, // ruleset/label
    pub gloss: String,
    pub head: Option<Atom>, // None: the rule only takes another rule out of play
    pub key: Atom,          // what it speaks about
    pub targets: Vec<Rc<str>>,
    pub overrides_all: bool,
    pub body: Vec<Premise>,
    pub due: Option<Expr>,
    pub periods: Vec<(Option<Date>, Option<Date>)>,
    pub at: Option<Expr>,
    pub waivable: bool,
    pub ruleset: usize,
    pub where_: Where,
    /// where the text it encodes is published, if its label does not say: an address, or a
    /// document and a place in it, `USC26@2018 45E(b)(1)`
    pub source: String,
    pub cites: Vec<Cite>, // the words it takes from that text
}

/// What a rule or a contradiction encodes: where its text is published, and what it quotes.
pub trait Cited {
    fn label(&self) -> &str;
    fn source(&self) -> &str;
    fn cites(&self) -> &[Cite];
    fn ruleset(&self) -> usize;

    /// The published text this encodes: its own source, or where its label's place is published.
    fn url(&self, program: &Program) -> String {
        if is_http(self.source()) {
            return self.source().to_string();
        }
        if let Some(c) = source_cite(self.source(), self.ruleset(), &Where::words("its source")) {
            return c.url(program);
        }
        let own = self.label().split_once('/').map(|x| x.1).unwrap_or("");
        program.published(self.ruleset(), own)
    }

    /// Its address, and that of each place it cites, opening at the words it takes from there.
    fn links(&self, program: &Program) -> Vec<String> {
        let own = self.label().split_once('/').map(|x| x.1).unwrap_or("");
        let mut cited: Vec<String> = vec![];
        for c in self.cites() {
            let u = c.url(program);
            if !u.is_empty() && !cited.contains(&u) {
                cited.push(u);
            }
        }
        let mine = if self.cites().iter().any(|c| c.place == own && !c.url(program).is_empty()) {
            vec![]
        } else {
            vec![self.url(program)]
        };
        mine.into_iter().chain(cited).filter(|u| !u.is_empty()).collect()
    }
}

impl Cited for Rule {
    fn label(&self) -> &str {
        &self.label
    }
    fn source(&self) -> &str {
        &self.source
    }
    fn cites(&self) -> &[Cite] {
        &self.cites
    }
    fn ruleset(&self) -> usize {
        self.ruleset
    }
}

/// Premises the law says cannot all be so.
#[derive(Clone, Debug)]
pub struct Contradiction {
    pub label: Rc<str>,
    pub gloss: String,
    pub body: Vec<Premise>,
    pub ruleset: usize,
    pub where_: Where,
    pub source: String,
    pub cites: Vec<Cite>,
}

impl Cited for Contradiction {
    fn label(&self) -> &str {
        &self.label
    }
    fn source(&self) -> &str {
        &self.source
    }
    fn cites(&self) -> &[Cite] {
        &self.cites
    }
    fn ruleset(&self) -> usize {
        self.ruleset
    }
}

impl Contradiction {
    /// As a rule that concludes nothing, for the checks of its premises.
    pub fn as_rule(&self) -> Rule {
        Rule {
            label: self.label.clone(), gloss: self.gloss.clone(), head: None, key: nothing(), targets: vec![],
            overrides_all: false, body: self.body.clone(), due: None, periods: vec![], at: None, waivable: false,
            ruleset: self.ruleset, where_: self.where_.clone(), source: self.source.clone(), cites: self.cites.clone(),
        }
    }
}

/// What a contradiction concludes, for the checks it shares with rules.
pub fn nothing() -> Atom {
    Atom { pred: "".into(), args: vec![], value: Expr::Implicit }
}

/// An attested event; or, with `because`, a value assumed for a stub.
#[derive(Clone, Debug)]
pub struct Event {
    pub atom: Atom,
    pub on: Option<Date>,
    pub attested: Vec<(Value, String)>, // (who, how)
    pub where_: Where,
    pub because: Option<String>, // Some for an assumption
}

impl Event {
    pub fn is_assumption(&self) -> bool {
        self.because.is_some()
    }
}

#[derive(Clone, Debug)]
pub struct Answer {
    pub atom: Atom,
    pub answer: Value,
    pub on: Date,
    pub by: Value,
    pub for_: Value,
    pub because: String,
    pub where_: Where,
}

#[derive(Clone, Debug)]
pub struct Challenge {
    pub atom: Atom,
    pub on: Date,
    pub by: Value,
    pub because: String,
    pub where_: Where,
}

#[derive(Clone, Debug)]
pub struct Expect {
    pub kind: &'static str, // value | none | asks | undecided
    pub atom: Atom,
    pub where_: Where,
    pub within: Option<Value>,
    pub words: String,
}

/// What a file says it is: public rules, a contract, a ledger or a case.
#[derive(Clone, Debug)]
pub struct Source {
    pub kind: String,
    pub name: String,
    pub title: String,
    pub parties: Vec<Value>,
    pub path: Option<PathBuf>,
    /// the documents its labels are places in, its own first
    pub documents: Vec<DocumentLine>,
    /// the root of the project it is in, whose documents it names
    pub root: Option<PathBuf>,
    pub types: IndexMap<String, Type>,
}

/// `document RCW@2026 84.36.381`: a document a file's labels are places in, the edition of it
/// they mean ("" for its default), and the place in it the file is about ("" for none).
#[derive(Clone, Debug)]
pub struct DocumentLine {
    pub code: String,
    pub edition: String,
    pub home: String,
    pub where_: Where,
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub sources: Vec<Source>,
    pub terms: IndexMap<Rc<str>, Decl>,
    pub facts: IndexMap<Rc<str>, Decl>,
    pub judgments: IndexMap<Rc<str>, Decl>,
    pub rules: Vec<Rule>,
    pub events: Vec<Event>,
    /// Attestations that a key has no entry, or a pattern has no further entries.
    pub denials: Vec<Event>,
    pub answers: Vec<Answer>,
    pub challenges: Vec<Challenge>,
    pub expects: Vec<Expect>,
    pub assumptions: Vec<Event>,
    pub contradictions: Vec<Contradiction>,
    pub order: Vec<Rc<str>>,
    pub scopes: HashMap<(Rc<str>, Exclusions), ScopePlan>,
    pub groups: IndexMap<Rc<str>, Vec<Rc<str>>>,
    pub demand: BTreeSet<Rc<str>>,
    pub hybrid: BTreeSet<Rc<str>>,
    pub warnings: Vec<Said>,
    pub units: IndexMap<String, Unit>,
    pub gap_tables: IndexMap<Rc<str>, String>,
    /// Tables with `otherwise EXPR`: fallback value when no row matches a ground lookup.
    pub table_otherwise: IndexMap<Rc<str>, (Atom, Expr, Where)>,
    /// Tables with a column of ranges: each row holds for a value within its range.
    pub ranges: IndexMap<Rc<str>, Ranges>,
    pub projects: IndexMap<PathBuf, project::Project>,
}

impl Program {
    pub fn main(&self) -> &Source {
        self.sources.last().unwrap()
    }

    pub fn declared(&self, pred: &str) -> Option<&Decl> {
        self.facts.get(pred).or_else(|| self.terms.get(pred)).or_else(|| self.judgments.get(pred))
    }

    /// The `(pattern atom, otherwise expression)` for a fact, term, or table that takes a value otherwise.
    pub fn otherwise_expr(&self, pred: &str) -> Option<(&Atom, &Expr)> {
        if let Some(d) = self.facts.get(pred).or_else(|| self.terms.get(pred)) {
            if let Some(e) = &d.otherwise {
                return Some((&d.atom, e));
            }
        }
        self.table_otherwise.get(pred).map(|(a, e, _)| (a, e))
    }

    /// The documents of the project a file is in, if it names any.
    pub fn registry(&self, ruleset: usize) -> Option<&cite::Registry> {
        let root = self.sources[ruleset].root.as_ref()?;
        self.projects.get(root).map(|p| &p.documents)
    }

    /// The edition of a document a file means: the one it declares, or the document's default.
    fn edition_meant(&self, ruleset: usize, code: &str) -> String {
        self.sources[ruleset].documents.iter().find(|d| d.code == code).map(|d| d.edition.clone()).unwrap_or_default()
    }

    /// A place in a document, in an edition, as a file means it. A place in a law set out in notes
    /// is hosted by the place the file is about.
    fn place<'a>(&'a self, ruleset: usize, work: &'a cite::Work, code: &str, edition: &str,
                 address: Option<cite::Address>) -> cite::Place<'a> {
        let edition = if edition.is_empty() { self.edition_meant(ruleset, code) } else { edition.to_string() };
        let host = if work.noted { self.noted_under(ruleset).map(Box::new) } else { None };
        cite::Place { work, code: code.to_string(), edition: work.edition(&edition), address, host }
    }

    /// The place a file is about: the first place its `document` lines give, or else the whole of
    /// the first document it names that has no places, such as a publication.
    pub fn home(&self, ruleset: usize) -> Option<cite::Place<'_>> {
        let registry = self.registry(ruleset)?;
        let documents = &self.sources[ruleset].documents;
        if let Some(d) = documents.iter().find(|d| !d.home.is_empty() && registry.work(&d.code).is_some()) {
            let work = registry.work(&d.code)?;
            let address = work.system.read_part(&d.home)?;
            return Some(self.place(ruleset, work, &d.code, &d.edition, Some(address)));
        }
        let (d, work) = documents.iter().filter_map(|d| registry.work(&d.code).map(|w| (d, w)))
            .find(|(_, w)| w.system == cite::System::Plain)?;
        Some(self.place(ruleset, work, &d.code, &d.edition, None))
    }

    /// The section whose notes set out the laws of a noted family, such as public laws, that a file
    /// cites: the one a `document PL 38` line gives, in the document the file is about, or else
    /// the place the file is about.
    pub fn noted_under(&self, ruleset: usize) -> Option<cite::Place<'_>> {
        let registry = self.registry(ruleset)?;
        let home = self.home(ruleset)?;
        let line = self.sources[ruleset].documents.iter()
            .find(|d| registry.works.get(&d.code).map(|w| w.noted).unwrap_or(false));
        let Some(line) = line else { return Some(home) };
        let address = home.work.system.read_part(&line.home)?;
        Some(cite::Place { address: Some(address), ..home })
    }

    /// The place a label of a file's is: in the document whose code it starts with (PL108-27.301(c)),
    /// or in the first of the file's documents to read an address at its start (152(b)(3)(A)-cut);
    /// or else in the place the file is about, at the subdivisions it gives, if any ((b)(2)(i)).
    pub fn label_place(&self, ruleset: usize, label: &str) -> Option<cite::Place<'_>> {
        let registry = self.registry(ruleset)?;
        if let Some((code, rest)) = registry.prefixed(label) {
            let work = registry.work(code)?;
            let address = work.system.read(rest).map(|(a, _)| a);
            return Some(self.place(ruleset, work, code, "", address));
        }
        for d in &self.sources[ruleset].documents {
            let Some(work) = registry.work(&d.code) else { continue };
            if let Some((address, _)) = work.system.read(label) {
                return Some(self.place(ruleset, work, &d.code, &d.edition, Some(address)));
            }
        }
        let mut home = self.home(ruleset)?;
        if let (Some((path, _)), Some(a)) = (cite::relative(label), home.address.as_mut()) {
            a.path.extend(path);
        }
        Some(home)
    }

    /// The place a cite names: in the document it names, or, without one, a document's code
    /// alone, or a place read as the file's labels are.
    pub fn cite_place(&self, c: &Cite) -> Option<cite::Place<'_>> {
        let registry = self.registry(c.ruleset)?;
        if !c.document.is_empty() {
            let (code, edition) = cite::split_edition(&c.document);
            let work = registry.work(code)?;
            let address = if c.place.is_empty() { None } else { Some(work.system.read(&c.place)?.0) };
            return Some(self.place(c.ruleset, work, code, edition, address));
        }
        if let Some(work) = registry.work(&c.place) {
            return Some(self.place(c.ruleset, work, &c.place, "", None));
        }
        self.label_place(c.ruleset, &c.place)
    }

    /// Every cite: of rules, contradictions and declarations, and each place a fact is defined in.
    pub fn all_cites(&self) -> impl Iterator<Item = &Cite> {
        let decls = self.terms.values().chain(self.facts.values()).chain(self.judgments.values());
        let decl_types = self.terms.values().chain(self.facts.values()).chain(self.judgments.values())
            .flat_map(|d| d.types.iter().filter_map(|t| t.as_ref()).chain(d.value_type.iter()));
        let type_cites = self.sources.iter().flat_map(|s| s.types.values()).chain(decl_types)
            .flat_map(|t| t.cites.iter().flatten());
        self.rules.iter().flat_map(|r| &r.cites).chain(self.contradictions.iter().flat_map(|c| &c.cites))
            .chain(decls.flat_map(|d| d.cites.iter().chain(&d.defined_at)))
            .chain(type_cites)
    }

    /// Each cite of the main file checked against the text the project keeps of the place it
    /// names: a table's cites, each row's, once.
    pub fn check_cites(&self) -> Vec<(&Cite, cite::Found, String)> {
        let main = self.sources.len() - 1;
        let Some(root) = self.sources[main].root.as_ref() else { return vec![] };
        let cites = self.all_cites().filter(|c| c.ruleset == main);
        let mut seen = HashSet::new();
        let mut out = vec![];
        for c in cites {
            if seen.insert((c.where_.line, &c.document, &c.place, &c.words)) {
                let (found, text) = cite::check(self.cite_place(c).as_ref(), root, &c.words);
                out.push((c, found, text));
            }
        }
        out
    }

    /// Each declaration of the main file whose gloss ends with a citation, and the citation: a
    /// `cites` line says that, as a link.
    pub fn glosses_citing(&self) -> Vec<(&Decl, &str)> {
        let main = self.main();
        let decls = self.terms.values().chain(self.facts.values()).chain(self.judgments.values());
        let mut out: Vec<(&Decl, &str)> = decls
            .filter(|d| d.where_.path.as_deref() == main.path.as_ref())
            .filter_map(|d| cite::gloss_cites(&d.gloss).map(|c| (d, c)))
            .collect();
        out.sort_by_key(|(d, _)| d.where_.line);
        out
    }

    /// Where the place one of a file's labels names is published, or "" where nothing says.
    pub fn published(&self, ruleset: usize, label: &str) -> String {
        self.label_place(ruleset, label).map(|p| p.url()).unwrap_or_default()
    }
}

// ---------------------------------------------------------------- tokens

pub const AGGREGATES: [&str; 6] = ["sum", "min", "max", "count", "latest", "marginal"];

/// Words the language uses. None of them can be a name; `:word` is the symbol.
pub const RESERVED: &[&str] = &[
    "public", "contract", "ledger", "case", "use", "term", "fact", "judgment", "rule", "table", "row", "event",
    "answer", "challenge", "expect", "unit", "source", "cites", "types", "otherwise", "over", "when",
    "overrides", "disapplies", "waivable", "from", "until", "at", "due", "for", "where", "and", "not", "judged",
    "sum", "of", "unencoded", "yes", "no", "attested", "by", "or", "via", "on", "is", "because", "within", "asks",
    "between", "answered", "open", "to", "settled", "stub", "assume", "contradiction", "exclusive", "events",
    "document", "without", "assuming",
];

pub fn reserved(word: &str) -> bool {
    RESERVED.contains(&word)
}

/// What loading has seen so far: every name read and where first, and the units declared.
pub struct LoadCtx {
    pub seen: Option<IndexMap<String, Where>>,
    pub units: IndexMap<String, Unit>,
    pub written: IndexMap<char, Unit>,
}

impl LoadCtx {
    fn fresh() -> LoadCtx {
        let mut units = IndexMap::new();
        units.insert("USD".to_string(), Unit::usd());
        let mut written = IndexMap::new();
        written.insert('$', Unit::usd());
        LoadCtx { seen: None, units, written }
    }
}

thread_local! {
    static CTX: RefCell<LoadCtx> = RefCell::new(LoadCtx::fresh());
}

pub fn with_ctx<T>(f: impl FnOnce(&mut LoadCtx) -> T) -> T {
    CTX.with(|c| f(&mut c.borrow_mut()))
}

/// The units declared so far, by name.
pub fn units_now() -> IndexMap<String, Unit> {
    with_ctx(|c| c.units.clone())
}

/// A line's tokens. Where `ground` is set, as in a ledger, a bare name is a symbol, since nothing
/// there can be a variable; elsewhere it is a variable, and `:name` is the symbol.
pub struct Tokens {
    pub where_: Where,
    pub items: Vec<(&'static str, String)>,
    pub places: Vec<Where>,
    pub pos: usize,
    pub ground: bool,
}

/// After `cites`, scan the raw cite text until `,`, an unmatched `)`, another `cites`, or the end
/// of the line (outside quotes and balanced parentheses).
fn scan_cite_clause(text: &str, start: usize) -> (String, usize) {
    let mut i = start;
    while i < text.len() {
        let c = text[i..].chars().next().unwrap();
        if text::is_space(c) {
            i += c.len_utf8();
        } else {
            break;
        }
    }
    let body_start = i;
    let mut quoted = false;
    let mut depth = 0usize;
    let edge = |x: Option<char>| x.map(|c| is_word_char(c) || c == '-').unwrap_or(false);
    while i < text.len() {
        let c = text[i..].chars().next().unwrap();
        if quoted {
            if c == '"' {
                if text[i + 1..].starts_with('"') {
                    i += 2;
                    continue;
                }
                quoted = false;
            }
            i += c.len_utf8();
            continue;
        }
        if c == '"' {
            quoted = true;
            i += 1;
            continue;
        }
        if c == '(' {
            depth += 1;
            i += 1;
            continue;
        }
        if c == ')' {
            if depth == 0 {
                break;
            }
            depth -= 1;
            i += 1;
            continue;
        }
        if c == ',' && depth == 0 {
            break;
        }
        if depth == 0 && text[i..].starts_with("cites") {
            let before = text[..i].chars().next_back();
            let after = text[i + 5..].chars().next();
            if !edge(before) && !edge(after) {
                break;
            }
        }
        i += c.len_utf8();
    }
    (text::strip(&text[body_start..i]).to_string(), i)
}

fn is_d(c: u8) -> bool {
    c.is_ascii_digit()
}

fn digits_at(b: &[u8], i: usize) -> usize {
    b[i.min(b.len())..].iter().take_while(|c| is_d(**c)).count()
}

/// `\d{1,3}(,\d{3})+(?!\d)|\d+`, then `(\.\d+)?`: the length of a number at the start, a comma
/// grouping only three digits; or 0.
fn grouped_number(b: &[u8]) -> usize {
    let lead = digits_at(b, 0);
    if lead == 0 {
        return 0;
    }
    let mut end = lead;
    if lead <= 3 {
        let mut ends = vec![];
        let mut j = lead;
        while j + 4 <= b.len() && b[j] == b',' && b[j + 1..j + 4].iter().all(|c| is_d(*c)) {
            j += 4;
            ends.push(j);
        }
        if let Some(e) = ends.iter().rev().find(|e| !(**e < b.len() && is_d(b[**e]))) {
            end = *e;
        }
    }
    if end < b.len() && b[end] == b'.' {
        let more = digits_at(b, end + 1);
        if more > 0 {
            end += 1 + more;
        }
    }
    end
}

/// The kind and length of the token that starts the text, as the language's patterns read it:
/// ws, date, period, pct, num, str or op.
fn token_at(text: &str) -> Option<(&'static str, usize)> {
    let b = text.as_bytes();
    let first = text.chars().next()?;
    if text::is_space(first) {
        let n: usize = text.chars().take_while(|c| text::is_space(*c)).map(|c| c.len_utf8()).sum();
        return Some(("ws", n));
    }
    if is_d(b[0]) {
        let lead = digits_at(b, 0);
        if lead >= 4 && b.len() >= 10 && b[4] == b'-' && digits_at(b, 5) >= 2 && b[7] == b'-'
            && digits_at(b, 8) >= 2 {
            return Some(("date", 10));
        }
        if lead >= 4 && b.len() > 5 && b[4] == b'-' {
            let end = if (b[5] == b'Q' && b.len() > 6 && (b'1'..=b'4').contains(&b[6])) || digits_at(b, 5) >= 2 {
                Some(7)
            } else {
                None
            };
            if let Some(e) = end {
                let ok = !(e < b.len() && (is_d(b[e]) || b[e] == b'-'));
                if ok {
                    return Some(("period", e));
                }
                // Q[1-4] failed the lookahead: \d{2} cannot match a Q
            }
        }
        // pct: \d+(\.\d+)?%
        let mut e = lead;
        if e < b.len() && b[e] == b'.' && digits_at(b, e + 1) > 0 {
            let f = e + 1 + digits_at(b, e + 1);
            if f < b.len() && b[f] == b'%' {
                return Some(("pct", f + 1));
            }
        }
        if e < b.len() && b[e] == b'%' {
            return Some(("pct", e + 1));
        }
        // num: \d[\d,]*(\.\d+)?
        while e < b.len() && (is_d(b[e]) || b[e] == b',') {
            e += 1;
        }
        if e < b.len() && b[e] == b'.' && digits_at(b, e + 1) > 0 {
            e += 1 + digits_at(b, e + 1);
        }
        return Some(("num", e));
    }
    if b[0] == b'"' {
        // "(?:[^"]|"")*"
        let mut i = 1;
        let mut last_pair = None;
        loop {
            if i >= b.len() {
                return last_pair.map(|p: usize| ("str", p + 1));
            }
            if b[i] == b'"' {
                if i + 1 < b.len() && b[i + 1] == b'"' {
                    last_pair = Some(i);
                    i += 2;
                    continue;
                }
                return Some(("str", i + 1));
            }
            i += 1;
        }
    }
    for op in ["<=", ">=", "!=", ".."] {
        if text.starts_with(op) {
            return Some(("op", 2));
        }
    }
    if "-+*/=<>(),:".contains(first) {
        return Some(("op", 1));
    }
    None
}

/// Where a name was first written, for those that keep it.
fn seen_at(name: &str, place: &Where) {
    if name != "_" && !reserved(name) {
        with_ctx(|ctx| {
            if let Some(seen) = ctx.seen.as_mut() {
                if !seen.contains_key(name) {
                    seen.insert(name.to_string(), place.clone());
                }
            }
        });
    }
}

impl Tokens {
    pub fn new(text: &str, place: &Where, ground: bool) -> LResult<Tokens> {
        let mut items = vec![];
        let mut i = 0;
        while i < text.len() {
            let c = text[i..].chars().next().unwrap();
            let next = text[i + c.len_utf8()..].chars().next();
            let sym = c == ':' && next.map(names::starts_name).unwrap_or(false);
            if sym || names::starts_name(c) {
                let start = if sym { i + 1 } else { i };
                let end = names::scan_name(text, start);
                let name = names::normal(&text[start..end]);
                let prev_kind = items.last().map(|x: &(&'static str, String)| x.0);
                if !sym && !ground && name == "cites" && !text[end..].starts_with('(')
                    && matches!(prev_kind, None | Some("sym" | "str" | "cite")) {
                    let (raw, after) = scan_cite_clause(text, end);
                    items.push(("cite", raw));
                    i = after;
                    continue;
                }
                seen_at(&name, place);
                items.push((if sym { "sym" } else { "name" }, name));
                i = end;
                continue;
            }
            if text::category(c) == "Sc" {
                // A sign and an amount, $30 or €1,470.50; a comma groups only three digits.
                let after = &text[i + c.len_utf8()..];
                let n = grouped_number(after.as_bytes());
                if n == 0 {
                    return Err(LangError::at(place, format!("{} must be followed by an amount", c)));
                }
                items.push(("money", format!("{}{}", c, &after[..n])));
                i += c.len_utf8() + n;
                continue;
            }
            let Some((kind, len)) = token_at(&text[i..]) else {
                if text::is_printable(c) && !text::is_space(c) {
                    return Err(LangError::at(place, format!("cannot read {}", text::repr(&text[i..]))));
                }
                return Err(LangError::at(place, format!("cannot read {}: invisible characters may only be in \
                    quotes and comments", names::describe(c))));
            };
            if kind == "num" {
                // "46, 8" is two numbers: only a comma with three digits after it groups.
                let n = grouped_number(text[i..].as_bytes());
                items.push(("num", text[i..i + n].to_string()));
                i += n;
                continue;
            }
            if kind != "ws" {
                items.push((kind, text[i..i + len].to_string()));
            }
            i += len;
        }
        let places = vec![place.clone(); items.len()];
        Ok(Tokens { where_: place.clone(), items, places, pos: 0, ground })
    }

    pub fn here(&self) -> &Where {
        self.places.get(self.pos).or_else(|| self.places.last()).unwrap_or(&self.where_)
    }

    pub fn peek(&self) -> (&'static str, &str) {
        self.peek_at(0)
    }

    pub fn peek_at(&self, offset: usize) -> (&'static str, &str) {
        match self.items.get(self.pos + offset) {
            Some((kind, text)) => (kind, text),
            None => ("end", ""),
        }
    }

    fn peek_kind(&self) -> &'static str {
        self.items.get(self.pos).map(|x| x.0).unwrap_or("end")
    }

    fn peek_text(&self) -> &str {
        self.items.get(self.pos).map(|x| x.1.as_str()).unwrap_or("")
    }

    pub fn next(&mut self) -> (&'static str, String) {
        let (kind, text) = self.peek();
        let t = (kind, text.to_string());
        self.pos += 1;
        t
    }

    pub fn at(&self, texts: &[&str]) -> bool {
        let kind = self.peek_kind();
        (kind == "op" || kind == "name") && texts.contains(&self.peek_text())
    }

    pub fn accept(&mut self, text: &str) -> bool {
        if self.at(&[text]) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// After a number, a name nobody declared as a unit is likely meant to be one.
    fn unit_hint(&self) -> String {
        let before = if self.pos > 0 { self.items.get(self.pos - 1).map(|x| x.0).unwrap_or("") } else { "" };
        if before == "num" && self.peek_kind() == "name" {
            format!("; no unit is called {}", self.peek_text())
        } else {
            String::new()
        }
    }

    pub fn error(&self, message: impl Into<String>) -> LangError {
        LangError::at(self.here(), message)
    }

    pub fn expect(&mut self, text: &str) -> LResult<()> {
        if !self.accept(text) {
            return Err(self.error(format!("expected {}, found {}{}", text::repr(text), text::repr(self.peek_text()),
                self.unit_hint())));
        }
        Ok(())
    }

    pub fn expect_kind(&mut self, kind: &str) -> LResult<String> {
        let (k, text) = self.next();
        if k != kind {
            return Err(self.error(format!("expected a {}, found {}", kind, text::repr(&text))));
        }
        Ok(text)
    }

    pub fn end(&self) -> LResult<()> {
        if self.peek_kind() != "end" {
            return Err(self.error(format!("did not expect {}{}", text::repr(self.peek_text()), self.unit_hint())));
        }
        Ok(())
    }
}

pub fn parse_date(t: &mut Tokens) -> LResult<Date> {
    let text = t.expect_kind("date")?;
    Date::parse(&text).map_err(|e| t.error(format!("{}: {}", text, e)))
}

/// What a string written in quotes says: a quotation mark inside it is written twice.
pub fn unquoted(text: &str) -> String {
    text[1..text.len() - 1].replace("\"\"", "\"")
}

pub fn parse_string(t: &mut Tokens) -> LResult<String> {
    Ok(unquoted(&t.expect_kind("str")?))
}

pub fn parse_optional_string(t: &mut Tokens) -> LResult<String> {
    if t.peek_kind() == "str" {
        parse_string(t)
    } else {
        Ok(String::new())
    }
}

fn op_of(text: &str) -> &'static str {
    match text {
        "+" => "+",
        "-" => "-",
        "*" => "*",
        "/" => "/",
        "=" => "=",
        "!=" => "!=",
        "<" => "<",
        "<=" => "<=",
        ">" => ">",
        ">=" => ">=",
        _ => panic!("no operator {}", text),
    }
}

pub fn parse_expr(t: &mut Tokens) -> LResult<Expr> {
    let mut left = parse_term(t)?;
    while t.at(&["+", "-"]) {
        let op = op_of(&t.next().1);
        left = Expr::Bin(op, Box::new(left), Box::new(parse_term(t)?));
    }
    Ok(left)
}

pub fn parse_term(t: &mut Tokens) -> LResult<Expr> {
    let mut left = parse_factor(t)?;
    while t.at(&["*", "/"]) {
        let op = op_of(&t.next().1);
        left = Expr::Bin(op, Box::new(left), Box::new(parse_factor(t)?));
    }
    Ok(left)
}

fn number(text: &str) -> Num {
    let n = if text.contains(',') { Num::parse(&text.replace(',', "")) } else { Num::parse(text) };
    n.unwrap_or_else(|| panic!("not a number: {}", text))
}

pub fn parse_factor(t: &mut Tokens) -> LResult<Expr> {
    if t.accept("(") {
        let e = parse_expr(t)?;
        t.expect(")")?;
        return Ok(e);
    }
    if t.accept("-") {
        return Ok(Expr::Bin("-", Box::new(Expr::Lit(Value::Num(Num::zero()))), Box::new(parse_factor(t)?)));
    }
    if t.peek_kind() == "date" {
        let first = parse_date(t)?;
        if t.accept("..") {
            // a span of days: 2025-07-01..2026-06-30
            let last = parse_date(t)?;
            if last < first {
                return Err(t.error(format!("a span cannot end, on {}, before it starts, on {}", last, first)));
            }
            return Ok(Expr::Lit(Value::Span(first, last)));
        }
        return Ok(Expr::Lit(Value::Date(first)));
    }
    let (kind, text) = t.next();
    if kind == "period" {
        let (year, rest_) = text.split_once('-').unwrap();
        let year: i32 = year.parse().unwrap();
        if let Some(q) = rest_.strip_prefix('Q') {
            return Ok(Expr::Lit(Value::Period(crate::values::Period::quarter(year, q.parse().unwrap()))));
        }
        let m: i32 = rest_.parse().unwrap();
        if !(1..=12).contains(&m) {
            return Err(t.error(format!("{} is not a month", text)));
        }
        return Ok(Expr::Lit(Value::Period(crate::values::Period::month(year, m))));
    }
    match kind {
        "money" => {
            let sign = text.chars().next().unwrap();
            let Some(unit) = with_ctx(|c| c.written.get(&sign).cloned()) else {
                return Err(t.error(format!("no unit is written {}", sign)));
            };
            let amount = number(&text[sign.len_utf8()..]);
            return Ok(Expr::Lit(Value::Qty(Qty::new(amount, Rc::new(vec![(unit, 1)])))));
        }
        "pct" => {
            return Ok(Expr::Lit(Value::Num(number(&text[..text.len() - 1]).div(&Num::int(100)))));
        }
        "num" => {
            let n = number(&text);
            if t.peek_kind() == "name" {
                // 500 points
                if let Some(unit) = with_ctx(|c| c.units.get(t.peek_text()).cloned()) {
                    t.next();
                    return Ok(Expr::Lit(Value::Qty(Qty::new(n, Rc::new(vec![(unit, 1)])))));
                }
            }
            return Ok(Expr::Lit(Value::Num(n)));
        }
        "str" => return Ok(Expr::Lit(Value::text(&unquoted(&text)))),
        "sym" => return Ok(Expr::Lit(Value::sym(&text))),
        "name" => {
            if text == "_" {
                return Ok(Expr::Wild);
            }
            if let Some(kind) = AGGREGATES.iter().find(|a| **a == text) {
                if t.accept("of") {
                    if t.at(&["("]) {
                        if !matches!(*kind, "sum" | "min" | "max" | "count") {
                            return Err(t.error(format!("{} of (...) is not supported: list aggregates work with sum, min, max, or count", kind)));
                        }
                        let items = parse_args(t)?;
                        if items.is_empty() {
                            return Err(t.error(format!("{} of (...) needs at least one expression", kind)));
                        }
                        return Ok(Expr::AggList(kind, items));
                    }
                    let atom = parse_atom(t)?;
                    // whatever its value is, unless it says: count of p(X) = V where V > 0
                    let value = if t.accept("=") { parse_factor(t)? } else { Expr::Wild };
                    let atom = Atom { value, ..atom };
                    let (mut by, mut at) = (None, None);
                    if *kind == "latest" || *kind == "marginal" {
                        t.expect("by")?;
                        by = Some(parse_expr(t)?);
                    }
                    if *kind == "marginal" {
                        // marginal of rate(Over) = R by Over at X: each rate on the part of X
                        // above its threshold and not above the next
                        t.expect("at")?;
                        at = Some(parse_expr(t)?);
                    }
                    return Ok(Expr::Sum(Rc::new(Agg { atom, where_: parse_where(t)?, kind, by, at })));
                }
            }
            let function = function_arity(&text);
            if t.at(&["("]) && !(t.ground && function.is_none()) {
                // a row: usd (1.08 ...)
                let Some(arity) = function else {
                    if reserved(&text) {
                        return Err(t.error(format!("{} is a word of the language, not a predicate", text)));
                    }
                    return Ok(Expr::Lookup(text.into(), parse_args(t)?));
                };
                let args = parse_args(t)?;
                if args.len() != arity {
                    return Err(t.error(format!("{} takes {} argument(s)", text, arity)));
                }
                return Ok(Expr::Call(text.into(), args));
            }
            if text == "yes" || text == "no" {
                return Ok(Expr::Lit(Value::Bool(text == "yes")));
            }
            if reserved(&text) && !t.ground {
                return Err(t.error(format!("{} is a word of the language; for the symbol, write :{}", text, text)));
            }
            return Ok(if t.ground { Expr::Lit(Value::sym(&text)) } else { Expr::Var(text.into()) });
        }
        _ => {}
    }
    Err(t.error(format!("expected a value, found {}", text::repr(&text))))
}

pub fn parse_args(t: &mut Tokens) -> LResult<Vec<Expr>> {
    t.expect("(")?;
    let mut args = vec![];
    if !t.at(&[")"]) {
        args.push(parse_expr(t)?);
        while t.accept(",") {
            args.push(parse_expr(t)?);
        }
    }
    t.expect(")")?;
    Ok(args)
}

pub fn parse_atom(t: &mut Tokens) -> LResult<Atom> {
    let pred = t.expect_kind("name")?;
    if reserved(&pred) {
        return Err(t.error(format!("{} is a word of the language, not a predicate", pred)));
    }
    Ok(Atom { pred: pred.into(), args: parse_args(t)?, value: Expr::Implicit })
}

pub fn parse_valued_atom(t: &mut Tokens) -> LResult<Atom> {
    let atom = parse_atom(t)?;
    if t.accept("=") {
        return Ok(Atom { value: parse_expr(t)?, ..atom });
    }
    Ok(atom)
}

const COMPARING: [&str; 6] = ["=", "!=", "<", "<=", ">", ">="];

pub fn parse_comparison(t: &mut Tokens) -> LResult<Expr> {
    let left = parse_expr(t)?;
    if !t.at(&COMPARING) {
        return Err(t.error("expected a comparison"));
    }
    let op = op_of(&t.next().1);
    if t.peek() == ("name", "one") && t.peek_at(1) == ("name", "of") {
        // X = one of (a, b, c): X = a or X = b or X = c; X != one of (...): none of them
        if op != "=" && op != "!=" {
            return Err(t.error(format!("one of (...) is compared with = or !=, not {}", op)));
        }
        t.next();
        t.next();
        t.expect("(")?;
        let mut parts = vec![Expr::Cmp(op, Box::new(left.clone()), Box::new(parse_expr(t)?))];
        while t.accept(",") {
            parts.push(Expr::Cmp(op, Box::new(left.clone()), Box::new(parse_expr(t)?)));
        }
        t.expect(")")?;
        if parts.len() < 2 {
            return Err(t.error("one of (...) wants two or more to choose from"));
        }
        return Ok(if op == "=" { Expr::Either(parts) } else { Expr::Both(parts) });
    }
    Ok(Expr::Cmp(op, Box::new(left), Box::new(parse_expr(t)?)))
}

/// Comparisons joined by `and` and `or`, `and` binding closer, in parentheses as need be.
pub fn parse_condition(t: &mut Tokens) -> LResult<Expr> {
    let mut options = vec![parse_conjunct(t)?];
    while t.accept("or") {
        options.push(parse_conjunct(t)?);
    }
    Ok(if options.len() == 1 { options.pop().unwrap() } else { Expr::Either(options) })
}

fn parse_conjunct(t: &mut Tokens) -> LResult<Expr> {
    let mut parts = vec![parse_condition_part(t)?];
    while t.accept("and") {
        parts.push(parse_condition_part(t)?);
    }
    Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Expr::Both(parts) })
}

fn parse_condition_part(t: &mut Tokens) -> LResult<Expr> {
    if t.at(&["("]) {
        // a condition in parentheses, or an expression that starts with one
        let start = t.pos;
        let attempt = (|| -> LResult<Option<Expr>> {
            t.next();
            let inner = parse_condition(t)?;
            t.expect(")")?;
            let mut after: Vec<&str> = COMPARING.to_vec();
            after.extend(["+", "-", "*", "/"]);
            Ok(if !t.at(&after) { Some(inner) } else { None })
        })();
        if let Ok(Some(inner)) = attempt {
            return Ok(inner);
        }
        t.pos = start;
    }
    parse_comparison(t)
}

pub fn parse_where(t: &mut Tokens) -> LResult<Vec<Expr>> {
    Ok(if t.accept("where") { vec![parse_condition(t)?] } else { vec![] })
}

pub fn parse_literal(t: &mut Tokens) -> LResult<Premise> {
    let lit = if t.accept("not") {
        let atom = parse_valued_atom(t)?;
        Premise::Not(atom, parse_where(t)?)
    } else if t.accept("judged") {
        let wanted = !t.accept("not");
        let mut atom = parse_atom(t)?;
        if t.accept("=") {
            // a judgment answered with a value
            if !wanted {
                return Err(t.error("a judgment answered with a value is read as judged j(...) = V"));
            }
            atom.value = parse_expr(t)?;
        }
        Premise::Judged(atom, wanted)
    } else if t.peek_kind() == "name" && t.peek_at(1) == ("op", "(")
        && function_arity(t.peek_text()).is_none() {
        let start = t.pos;
        let atom = parse_valued_atom(t)?;
        if t.at(&["without", "assuming"]) {
            let mut scope = Scope { without: Exclusions::default(), assuming: vec![] };
            while t.at(&["without", "assuming"]) {
                if t.accept("assuming") {
                    scope.assuming.push(parse_valued_atom(t)?);
                } else {
                    t.expect("without")?;
                    if t.peek_kind() == "str" {
                        scope.without.rules.insert(names::normal(&parse_string(t)?).into());
                    } else {
                        scope.without.predicates.insert(t.expect_kind("name")?.into());
                    }
                }
            }
            Premise::Scoped(atom, Box::new(scope))
        } else if t.peek_kind() != "end" {
            // not an atom after all: a condition that reads a term
            t.pos = start;
            Premise::Cond(parse_condition(t)?)
        } else {
            Premise::Atom(atom)
        }
    } else {
        Premise::Cond(parse_condition(t)?)
    };
    t.end()?;
    Ok(lit)
}

// ---------------------------------------------------------------- files

#[derive(Clone, Debug)]
pub struct Line {
    pub text: String,
    pub where_: Where,
    pub indent: usize, // how far in it is written
}

pub fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c == '#' && !quoted {
            return &line[..i];
        }
    }
    line
}

/// The file's blocks; from `text` where an editor holds it open, unsaved.
pub fn read_blocks(path: &Path, text: Option<&str>) -> LResult<Vec<Vec<Line>>> {
    let saved;
    let text = match text {
        Some(t) => t,
        None => {
            saved = fs::read_to_string(path).map_err(|e| LangError::plain(e.to_string()))?;
            &saved
        }
    };
    let mut blocks: Vec<Vec<Line>> = vec![];
    for (n, raw) in text::splitlines(text).into_iter().enumerate() {
        let n = n + 1;
        for c in raw.chars() {
            if names::is_reordering(c) {
                return Err(LangError::at(&Where::at(path, n), format!("{} changes the order in which text is \
                    shown from the order in which it is read", names::describe(c))));
            }
        }
        let text = text::rstrip(strip_comment(raw));
        if text::strip(text).is_empty() {
            continue;
        }
        let indent = text.chars().count() - text::lstrip(text).chars().count();
        let line = Line { text: text::strip(text).to_string(), where_: Where::at(path, n), indent };
        if text::is_space(text.chars().next().unwrap()) {
            let Some(last) = blocks.last_mut() else {
                return Err(LangError::at(&line.where_, "an indented line with nothing above it"));
            };
            if line.text.starts_with('"') && last.len() == 1 {
                // a gloss too long for its line
                last[0].text.push(' ');
                last[0].text.push_str(&line.text);
            } else {
                last.push(line);
            }
        } else {
            blocks.push(vec![line]);
        }
    }
    Ok(blocks)
}

/// The program a file and all it uses make. `open_files` gives the text of files an editor holds
/// open, by resolved path, to be read in place of what is saved.
pub fn load(path: &Path, open_files: Option<&IndexMap<PathBuf, String>>) -> LResult<Program> {
    let empty = IndexMap::new();
    let open_files = open_files.unwrap_or(&empty);
    let mut program = Program::default();
    with_ctx(|c| {
        *c = LoadCtx::fresh();
        c.seen = Some(IndexMap::new());
    });
    let result = load_file(&fs::resolve(path), &mut program, &mut HashSet::new(), open_files);
    let (seen, units) = with_ctx(|c| {
        let out = (c.seen.take().unwrap_or_default(), c.units.clone());
        *c = LoadCtx::fresh();
        out
    });
    result?;
    program.units = units;
    if program.sources.is_empty() {
        return Err(LangError::plain(format!("{}: nothing in it", path.display())));
    }
    check(&mut program)?;
    program.warnings = names::deceptive(&seen);
    Ok(program)
}

fn load_file(path: &Path, program: &mut Program, seen: &mut HashSet<PathBuf>,
             open_files: &IndexMap<PathBuf, String>) -> LResult<()> {
    if seen.contains(path) {
        return Ok(());
    }
    seen.insert(path.to_path_buf());
    if !fs::exists(path) && !open_files.contains_key(path) {
        return Err(LangError::plain(format!("no such file: {}", path.display())));
    }
    let blocks = read_blocks(path, open_files.get(path).map(|s| s.as_str()))?;
    if blocks.is_empty() {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        return Err(LangError::plain(format!("{}: empty", name)));
    }
    let source = parse_header(&blocks[0], path)?;
    for block in &blocks[1..] {
        if word(&block[0].text) == "use" {
            let used = used_file(&block[0], path, program)?;
            load_file(&used, program, seen, open_files)?;
        }
    }
    // Units first, so that amounts in them can be read anywhere in the file; then types.
    let mut rest_: Vec<&Vec<Line>> = blocks[1..].iter().collect();
    rest_.sort_by_key(|b| match word(&b[0].text) {
        "unit" => 0,
        "types" | "document" => 1,
        _ => 2,
    });
    // Its own rules see it by number: it is the next source, as nothing else is read meanwhile.
    let kind = source.kind.clone();
    program.sources.push(source);
    let index = program.sources.len() - 1;
    let finished = (|| -> LResult<()> {
        for block in rest_ {
            let k = word(&block[0].text);
            if k == "use" {
                continue;
            }
            if !BLOCKS.contains(&k) {
                return Err(LangError::at(&block[0].where_, format!("{} does not start anything", text::repr(k))));
            }
            let law: &[&str] = &["unit", "document", "types", "term", "fact", "judgment", "rule", "table",
                "stub", "contradiction", "exclusive"];
            let allowed: &[&str] = match kind.as_str() {
                "public" | "contract" => law,
                "ledger" => &["event", "events", "answer", "challenge", "assume"],
                _ => &["event", "events", "answer", "challenge", "assume", "expect"],
            };
            if !allowed.contains(&k) {
                return Err(LangError::at(&block[0].where_, format!("a {} file cannot hold a {}", kind, k)));
            }
            parse_block(k, block.clone(), index, program)?;
        }
        check_cites(program, index)
    })();
    if finished.is_err() {
        program.sources.pop();
    }
    finished
}

/// The file a `use` line means: a name is a file under the project's root, wherever it is
/// written, and a path in quotes is a file from where the line is.
fn used_file(line: &Line, path: &Path, program: &mut Program) -> LResult<PathBuf> {
    let text = rest(&line.text);
    let dir = path.parent().unwrap_or(Path::new(""));
    if text.starts_with('"') {
        let mut t = Tokens::new(text, &line.where_, false)?;
        let found = fs::resolve(&dir.join(parse_string(&mut t)?));
        t.end()?;
        return Ok(found);
    }
    let Some(parts) = project::parts_of(text) else {
        return Err(LangError::at(&line.where_, format!("use takes a name, such as rules.fica, or a path in \
            quotes; not {}", text::repr(text))));
    };
    let Some(root) = project::find_root(dir) else {
        return Err(LangError::at(&line.where_, format!("use {} needs a project, and there is no {} in {} or \
            above it. A file outside a project is used by its path, in quotes.", text, project::MARKER,
            dir.display())));
    };
    read_project(&root, &line.where_, program)?;
    let found = project::file(&root, &parts);
    if !fs::exists(&found) {
        let relative = found.strip_prefix(&root).unwrap_or(&found);
        return Err(LangError::at(&line.where_, format!("no such file: {}, in the project {} at {}",
            relative.display(), program.projects[&root].name, root.display())));
    }
    Ok(fs::resolve(&found))
}

/// The project at a root, read once.
fn read_project(root: &Path, place: &Where, program: &mut Program) -> LResult<()> {
    if !program.projects.contains_key(root) {
        let p = project::read(root).map_err(|e| LangError::at(place, e.0))?;
        program.projects.insert(root.to_path_buf(), p);
    }
    Ok(())
}

/// `document CODE[@EDITION] [PLACE]`: a document the file's labels are places in.
fn parse_document(block: &[Line], index: usize, program: &mut Program) -> LResult<()> {
    let line = &block[0];
    let place = &line.where_;
    let words: Vec<String> = block.iter().flat_map(|l| text::split(&l.text).into_iter().map(str::to_string))
        .skip(1).collect();
    if words.is_empty() || words.len() > 2 {
        return Err(LangError::at(place, "document takes a document's code, with an edition after @ if it is not \
            the default, and the place in it the file is about, if any: document RCW@2026 84.36.381"));
    }
    let (code, edition) = cite::split_edition(&words[0]);
    let home = words.get(1).cloned().unwrap_or_default();
    let path = program.sources[index].path.clone().unwrap_or_default();
    let dir = path.parent().unwrap_or(Path::new(""));
    let Some(root) = project::find_root(dir) else {
        return Err(LangError::at(place, format!("document {} needs a project, whose documents/ says what it is, \
            and there is no {} in {} or above it", code, project::MARKER, dir.display())));
    };
    read_project(&root, place, program)?;
    let registry = &program.projects[&root].documents;
    // a family set out in notes, by its own code, says under which section: document PL 38
    let noted = registry.works.get(code).filter(|w| w.noted && w.family.is_some());
    if noted.is_some() && (home.is_empty() || !edition.is_empty()) {
        return Err(LangError::at(place, format!("document {} says under which section the notes set out the \
            laws it cites: document {} 38", code, code)));
    }
    let Some(work) = registry.work(code).or(noted) else {
        let known: Vec<&str> = registry.works.keys().map(|k| k.as_str()).collect();
        return Err(LangError::at(place, format!("there is no document {} in {}: {}", text::repr(code),
            root.join(cite::DIRECTORY).display(), if known.is_empty() { "it has none".to_string() } else {
                format!("it has {}", known.join(", ")) })));
    };
    if !edition.is_empty() && work.edition(edition).is_none() {
        let known: Vec<&str> = work.editions.keys().map(|k| k.as_str()).collect();
        return Err(LangError::at(place, format!("{} has no edition {}: it has {}", code, text::repr(edition),
            known.join(", "))));
    }
    if !home.is_empty() && work.system.read_part(&home).is_none() {
        return Err(LangError::at(place, format!("{} is not a place in {}, whose places are written as {} \
            writes them", text::repr(&home), code, work.system.name())));
    }
    let source = &mut program.sources[index];
    if source.documents.iter().any(|d| d.code == code) {
        return Err(LangError::at(place, format!("document {} is named twice", code)));
    }
    source.root = Some(root);
    source.documents.push(DocumentLine { code: code.to_string(), edition: edition.to_string(), home, where_: place.clone() });
    Ok(())
}

/// That each document a file's cites name is one its project has, in an edition it has, and that
/// the place is written as the document writes its places.
fn check_cites(program: &mut Program, index: usize) -> LResult<()> {
    let sources = program.rules.iter().map(|r| (&r.source, &r.where_, r.ruleset))
        .chain(program.contradictions.iter().map(|c| (&c.source, &c.where_, c.ruleset)))
        .filter(|(_, _, r)| *r == index).filter_map(|(s, w, _)| source_cite(s, index, w));
    let cites: Vec<Cite> = program.all_cites().filter(|c| c.ruleset == index && !c.document.is_empty()).cloned()
        .chain(sources.collect::<Vec<_>>()).collect();
    if cites.is_empty() {
        return Ok(());
    }
    if program.sources[index].root.is_none() {
        let path = program.sources[index].path.clone().unwrap_or_default();
        if let Some(root) = project::find_root(path.parent().unwrap_or(Path::new(""))) {
            read_project(&root, &cites[0].where_, program)?;
            program.sources[index].root = Some(root);
        }
    }
    for c in &cites {
        let (code, edition) = cite::split_edition(&c.document);
        let Some(registry) = program.registry(index) else {
            return Err(LangError::at(&c.where_, format!("cites {}: a file outside a project has no documents to \
                cite", code)));
        };
        let Some(work) = registry.work(code) else {
            return Err(LangError::at(&c.where_, format!("cites {}: there is no such document", code)));
        };
        if work.edition(edition).is_none() && !work.noted {
            return Err(LangError::at(&c.where_, format!("cites {}: {} has no edition {}", c.document, code,
                text::repr(edition))));
        }
        if !c.place.is_empty() && !matches!(work.system.read(&c.place), Some((_, ""))) {
            return Err(LangError::at(&c.where_, format!("cites {} {}: not a place in {}, whose places are written \
                as {} writes them", code, c.place, code, work.system.name())));
        }
    }
    Ok(())
}

pub fn word(text: &str) -> &str {
    text::split_once_ws(text).0
}

pub fn rest(text: &str) -> &str {
    text::split_once_ws(text).1
}

/// Before the first space, and after it.
fn partition_space(text: &str) -> (&str, &str) {
    match text.split_once(' ') {
        Some((a, b)) => (a, b),
        None => (text, ""),
    }
}

fn joined(block: &[Line], skip_first_word: bool, ground: bool) -> LResult<Tokens> {
    let mut items = vec![];
    let mut places = vec![];
    for (k, line) in block.iter().enumerate() {
        let text = if k == 0 && skip_first_word { rest(&line.text) } else { line.text.as_str() };
        let t = Tokens::new(text, &line.where_, ground)?;
        items.extend(t.items);
        places.extend(t.places);
    }
    Ok(Tokens { where_: block[0].where_.clone(), items, places, pos: 0, ground })
}

fn stamp_type_cites(ty: &mut Type, index: usize) {
    for group in &mut ty.cites {
        for c in group {
            if c.ruleset == usize::MAX {
                c.ruleset = index;
            }
        }
    }
}

fn parse_header(block: &[Line], path: &Path) -> LResult<Source> {
    let kind = word(&block[0].text).to_string();
    let place = &block[0].where_;
    if !["public", "contract", "ledger", "case"].contains(&kind.as_str()) {
        return Err(LangError::at(place, "a file starts by saying it is a public, contract, ledger or case"));
    }
    let (name, tail) = partition_space(rest(&block[0].text));
    let name = names::normal(name);
    let mut texts = vec![tail];
    texts.extend(block[1..].iter().map(|l| l.text.as_str()));
    let mut t = Tokens::new(&texts.join(" "), place, true)?;
    let title = parse_optional_string(&mut t)?;
    let mut parties = vec![];
    if kind == "contract" {
        t.expect("between")?;
        parties = parse_symbols(&mut t)?;
    }
    t.end()?;
    Ok(Source { kind, name, title, parties, path: Some(path.to_path_buf()), documents: vec![], root: None,
                types: IndexMap::new() })
}

fn parse_symbols(t: &mut Tokens) -> LResult<Vec<Value>> {
    let mut out = vec![parse_factor(t)?];
    while t.accept(",") {
        out.push(parse_factor(t)?);
    }
    let mut values = vec![];
    for s in out {
        match s {
            Expr::Lit(v @ Value::Sym(_)) => values.push(v),
            _ => return Err(t.error("expected the name of a party")),
        }
    }
    Ok(values)
}

/// Name, or Name: type: an argument's name and its type, or None. Where `noted`, words in quotes
/// after the type say what the argument is: Payer: symbol "who paid it".
fn parse_typed_name(t: &mut Tokens, noted: bool) -> LResult<(Rc<str>, Option<Type>)> {
    let (kind, name) = t.next();
    if kind != "name" || reserved(&name) || name == "_" {
        return Err(t.error(format!("expected the name of an argument, found {}", text::repr(&name))));
    }
    let mut typ = None;
    if t.accept(":") {
        typ = Some(parse_type(t, &units_now())?);
    } else if t.peek_kind() == "sym" {
        // Name:type, without the space
        let pos = t.pos;
        t.items[pos].0 = "name";
        typ = Some(parse_type(t, &units_now())?);
    }
    if let Some(ty) = &typ {
        if noted && t.peek_kind() == "str" {
            typ = Some(ty.noted(&parse_string(t)?));
        }
    }
    Ok((name.into(), typ))
}

type Declared = (Atom, Vec<Option<Type>>, Option<Type>);

/// NAME(Arg: type, ...) [= Value: type]: an atom of variables, each with a type or none. One left
/// out is taken from the file's types line.
fn parse_declared(t: &mut Tokens, source: &Source, valued: bool) -> LResult<Declared> {
    let pred = t.expect_kind("name")?;
    if reserved(&pred) {
        return Err(t.error(format!("{} is a word of the language, not a predicate", pred)));
    }
    t.expect("(")?;
    let mut args = vec![];
    let mut types = vec![];
    if !t.at(&[")"]) {
        loop {
            let (arg, typ) = parse_typed_name(t, true)?;
            args.push(arg);
            types.push(typ);
            if !t.accept(",") {
                break;
            }
        }
    }
    t.expect(")")?;
    let (mut value, mut value_type) = (Expr::Lit(Value::Bool(true)), None);
    let mut value_name = None;
    if valued && t.accept("=") {
        let (name, typ) = parse_typed_name(t, false)?; // words after it are the gloss
        value = Expr::Var(name.clone());
        value_type = typ;
        value_name = Some(name);
    }
    let mut names_used: Vec<&Rc<str>> = args.iter().collect();
    names_used.extend(value_name.iter());
    let unique: HashSet<&Rc<str>> = names_used.iter().copied().collect();
    if unique.len() != names_used.len() {
        return Err(t.error(format!("{} names an argument twice", pred)));
    }
    let types: Vec<Option<Type>> = args.iter().zip(types)
        .map(|(a, typ)| typ.or_else(|| source.types.get(&**a).cloned()))
        .collect();
    if value_type.is_none() {
        if let Some(name) = &value_name {
            value_type = source.types.get(&**name).cloned();
        }
    }
    Ok((Atom { pred: pred.into(), args: args.into_iter().map(Expr::Var).collect(), value }, types, value_type))
}

fn parse_types(block: &[Line], index: usize, source: &mut Source) -> LResult<()> {
    let mut t = joined(block, true, false)?;
    loop {
        let (name, typ) = parse_typed_name(&mut t, true)?;
        let Some(mut typ) = typ else {
            return Err(t.error(format!("expected ':' and a type after {}", name)));
        };
        stamp_type_cites(&mut typ, index);
        if source.types.contains_key(&*name) {
            return Err(t.error(format!("{} is given a type twice", name)));
        }
        source.types.insert(name.to_string(), typ);
        if !t.accept(",") {
            break;
        }
    }
    t.end()
}

/// A declaration's first line, and any after it that do not start one of its clauses.
fn head_lines(block: &[Line], clauses: &[&str]) -> LResult<Tokens> {
    let mut end = 1;
    let mut depth = 0i32;
    let count = |text: &str, depth: &mut i32| {
        let mut quoted = false;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if quoted {
                if c == '"' {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                    } else {
                        quoted = false;
                    }
                }
            } else if c == '"' {
                quoted = true;
            } else if c == '(' {
                *depth += 1;
            } else if c == ')' {
                *depth -= 1;
            }
        }
    };
    count(&block[0].text, &mut depth);
    for line in &block[1..] {
        if depth <= 0 && clauses.contains(&word(&line.text)) {
            break;
        }
        count(&line.text, &mut depth);
        end += 1;
    }
    joined(&block[..end], true, false)
}

/// An argument that names who may attest or answer is a party.
fn with_parties(types: Vec<Option<Type>>, atom: &Atom, patterns: &[&Expr]) -> Vec<Option<Type>> {
    let mut types = types;
    for p in patterns {
        if let Expr::Var(_) = p {
            if let Some(i) = atom.args.iter().position(|a| a == *p) {
                if types[i].is_none() {
                    types[i] = Some(Type::party());
                }
            }
        }
    }
    types
}

pub(crate) fn braces() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"\{([^{}]*)\}").unwrap())
}

/// asks "words" [or "words"]: how an interview asks for it, with {Arg} where an argument's value
/// goes, or {Arg's} for whose it is; and, after `or`, what answering none means.
fn parse_asks(t: &mut Tokens, atom: &Atom) -> LResult<(String, String)> {
    let mut texts = vec![parse_string(t)?];
    if t.accept("or") {
        texts.push(parse_string(t)?);
    }
    let mut known: HashSet<&str> = atom.args.iter().filter_map(|a| a.var_name()).map(|n| &**n).collect();
    if let Expr::Var(n) = &atom.value {
        known.insert(n);
    }
    for text in &texts {
        for m in braces().captures_iter(text) {
            let name = &m[1];
            let name = name.strip_suffix("'s").unwrap_or(name);
            if !known.contains(name) {
                return Err(t.error(format!("{} has no argument {} to ask with", atom.pred, name)));
            }
        }
    }
    let second = texts.get(1).cloned().unwrap_or_default();
    Ok((texts.swap_remove(0), second))
}

/// Validate an `otherwise EXPR` expression against the declaration or table pattern it belongs to.
fn validate_otherwise(e: &Expr, atom: &Atom, place: &Where) -> LResult<()> {
    if !matches!(atom.value, Expr::Var(_)) {
        return match e {
            Expr::Lit(Value::Bool(_)) => Ok(()),
            _ => Err(LangError::at(place, format!("otherwise: {} is yes or no", atom.pred))),
        };
    }
    fn plain(e: &Expr, atom: &Atom, place: &Where) -> LResult<()> {
        match e {
            Expr::Lit(_) => Ok(()),
            Expr::Var(n) if atom.args.iter().any(|a| a.var_name() == Some(n)) => Ok(()),
            Expr::Var(n) => Err(LangError::at(place, format!("{} has no argument {}: a value otherwise is worked out from \
                its arguments alone", atom.pred, n))),
            Expr::Bin(_, l, r) => {
                plain(l, atom, place)?;
                plain(r, atom, place)
            }
            Expr::Call(_, args) => args.iter().try_for_each(|a| plain(a, atom, place)),
            _ => Err(LangError::at(place, format!("a value otherwise for {} is worked out from its arguments alone, \
                reading nothing", atom.pred))),
        }
    }
    plain(e, atom, place)
}

/// otherwise EXPR: a value for a declaration, worked out from its arguments alone (or yes/no for a boolean one).
fn parse_otherwise(t: &mut Tokens, atom: &Atom) -> LResult<Expr> {
    let e = if t.accept("false") { Expr::Lit(Value::Bool(false)) } else { parse_expr(t)? };
    validate_otherwise(&e, atom, &t.where_)?;
    Ok(e)
}

fn parse_fact(block: &[Line], source: &Source, program: &mut Program) -> LResult<()> {
    let mut head = head_lines(block, &["attested", "asks", "defined", "otherwise"])?;
    let (atom, types, value_type) = parse_declared(&mut head, source, true)?;
    let gloss = parse_optional_string(&mut head)?;
    head.end()?;
    let mut attesters: Vec<Expr> = vec![];
    let mut asks = (String::new(), String::new());
    let mut defined_in = String::new();
    let mut defined_at = vec![];
    let mut otherwise = None;
    let mut closed = false;
    let mut each = false;
    for line in &block[1..] {
        if word(&line.text) == "otherwise" {
            let mut t = Tokens::new(&line.text, &line.where_, false)?;
            t.expect("otherwise")?;
            if otherwise.is_some() || closed {
                return Err(t.error(format!("{} is given a value otherwise twice", atom.pred)));
            }
            closed = t.accept("absent");
            if !closed {
                otherwise = Some(parse_otherwise(&mut t, &atom)?);
            }
            t.end()?;
            continue;
        }
        if word(&line.text) == "defined" {
            // defined in PLACE: the law that works it out, not encoded yet; the fact stands in for it
            let tail = rest(&line.text);
            let place = text::strip(rest(tail));
            if word(tail) != "in" || place.is_empty() {
                return Err(LangError::at(&line.where_, "write where the law that defines it is: defined in 1222(6)"));
            }
            defined_in = place.to_string();
            for item in place.split(',') {
                let words: Vec<&str> = text::split(item);
                let (document, place) = match &words[..] {
                    [p] => (String::new(), names::normal(p)),
                    [d, p] if cite::looks_like_code(d) => (names::normal(d), names::normal(p)),
                    _ => return Err(LangError::at(&line.where_, format!("defined in takes places, each after its \
                        document where it is not the file's, and a comma between: defined in 1222(6), CFR26 1.101-4; \
                        not {}", text::repr(text::strip(item))))),
                };
                defined_at.push(Cite { document, place, words: String::new(), ruleset: 0, where_: line.where_.clone() });
            }
            continue;
        }
        if word(&line.text) == "asks" {
            let mut t = Tokens::new(&line.text, &line.where_, false)?;
            t.expect("asks")?;
            each = t.accept("each");
            asks = parse_asks(&mut t, &atom)?;
            t.end()?;
        }
        if word(&line.text) != "attested" {
            continue;
        }
        let mut t = Tokens::new(&line.text, &line.where_, false)?;
        t.expect("attested")?;
        t.expect("by")?;
        let mut found = vec![parse_factor(&mut t)?];
        while t.accept("or") {
            found.push(parse_factor(&mut t)?);
        }
        t.end()?;
        attesters = found;
    }
    if attesters.is_empty() {
        return Err(LangError::at(&block[0].where_, format!("say who may attest {}", atom.pred)));
    }
    let types = with_parties(types, &atom, &attesters.iter().collect::<Vec<_>>());
    let mut decl = Decl::new(atom, block[0].where_.clone(), types, value_type);
    decl.gloss = gloss;
    decl.attesters = attesters;
    decl.defined_in = defined_in;
    decl.defined_at = defined_at;
    decl.otherwise = otherwise;
    decl.closed = closed;
    decl.asks = asks.0;
    decl.asks_none = asks.1;
    if each && !decl.types.iter().any(|t| t.as_ref().map(|t| &*t.kind == "one_of").unwrap_or(false)) {
        return Err(LangError::at(&block[0].where_, format!(
            "{} asks each, but none of its arguments is one of a list of values to name", decl.atom.pred)));
    }
    decl.asks_each = each;
    declare(&mut program.facts, decl)
}

fn declare(table: &mut IndexMap<Rc<str>, Decl>, decl: Decl) -> LResult<()> {
    let pred = decl.atom.pred.clone();
    if let Some(old) = table.get(&pred) {
        return Err(LangError::at(&decl.where_, format!("{} is already declared at {}", pred, old.where_)));
    }
    table.insert(pred, decl);
    Ok(())
}

fn unit_pattern() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r#"^(?P<name>\S+)\s*(?P<gloss>"(?:[^"]|"")*")?\s*(minor\s+(?P<minor>\d+))?\s*(written\s+(?P<written>\S+))?$"#).unwrap())
}

/// unit NAME "gloss" [minor PLACES] [written SIGN]
fn parse_unit(block: &[Line]) -> LResult<()> {
    let place = &block[0].where_;
    let mut texts = vec![rest(&block[0].text)];
    texts.extend(block[1..].iter().map(|l| l.text.as_str()));
    let text = texts.join(" ");
    let Some(m) = unit_pattern().captures(&text) else {
        return Err(LangError::at(place, "unit NAME \"what it is\" minor PLACES written SIGN"));
    };
    let name = names::normal(&m["name"]);
    if !names::starts_name(name.chars().next().unwrap()) || names::scan_name(&name, 0) != name.len()
        || reserved(&name) {
        return Err(LangError::at(place, format!("{} cannot be the name of a unit", text::repr(&name))));
    }
    if with_ctx(|c| c.units.contains_key(&name)) {
        return Err(LangError::at(place, format!("there is already a unit {}", name)));
    }
    let sign = m.name("written").map(|s| s.as_str().to_string());
    let mut sign_char = None;
    if let Some(s) = &sign {
        let mut chars = s.chars();
        let c = chars.next().unwrap();
        if chars.next().is_some() || text::category(c) != "Sc" {
            return Err(LangError::at(place, "a unit is written with one currency sign, such as € or £"));
        }
        if let Some(old) = with_ctx(|ctx| ctx.written.get(&c).cloned()) {
            return Err(LangError::at(place, format!("{} already writes {}", c, old)));
        }
        sign_char = Some(c);
    }
    let gloss = m.name("gloss").map(|g| unquoted(g.as_str())).unwrap_or_default();
    let minor = m.name("minor").map(|d| d.as_str().parse::<u32>().unwrap());
    let unit = Unit::new(&name, &gloss, minor, sign.as_deref().unwrap_or(""));
    with_ctx(|c| {
        c.units.insert(name.clone(), unit.clone());
        if let Some(s) = sign_char {
            c.written.insert(s, unit);
        }
        if let Some(seen) = c.seen.as_mut() {
            seen.entry(name.clone()).or_insert_with(|| place.clone());
        }
    });
    Ok(())
}

fn parse_term_decl(block: &[Line], source: &Source, program: &mut Program) -> LResult<()> {
    let mut t = joined(block, true, false)?;
    let (atom, types, value_type) = parse_declared(&mut t, source, true)?;
    let mut over = None;
    if t.accept("over") {
        let name = t.expect_kind("name")?;
        let names_: Vec<&str> = atom.args.iter().map(|a| &**a.var_name().unwrap()).collect();
        match names_.iter().position(|n| *n == name) {
            Some(i) => over = Some(i),
            None => return Err(t.error(format!("{} has no argument {} to rest on itself over", atom.pred, name))),
        }
    }
    let mut otherwise = None;
    if t.accept("otherwise") {
        otherwise = Some(parse_otherwise(&mut t, &atom)?);
    }
    let gloss = parse_optional_string(&mut t)?;
    if otherwise.is_none() && t.accept("otherwise") {
        otherwise = Some(parse_otherwise(&mut t, &atom)?);
    }
    t.end()?;
    let mut decl = Decl::new(atom, t.where_.clone(), types, value_type);
    decl.gloss = gloss;
    decl.over = over;
    decl.otherwise = otherwise;
    declare(&mut program.terms, decl)
}

/// stub NAME(Arg[: type], ...) [= Var[: type]] "gloss" [asks "words"]: a word the rules rest on
/// whose law is not encoded yet.
fn parse_stub(block: &[Line], source: &Source, program: &mut Program) -> LResult<()> {
    let mut t = joined(block, true, false)?;
    let (atom, types, value_type) = parse_declared(&mut t, source, true)?;
    let gloss = parse_string(&mut t)?;
    let (asks, none) = if t.accept("asks") { parse_asks(&mut t, &atom)? } else { (String::new(), String::new()) };
    t.end()?;
    let mut decl = Decl::new(atom, t.where_.clone(), types, value_type);
    decl.gloss = gloss;
    decl.stub = true;
    decl.asks = asks;
    decl.asks_none = none;
    declare(&mut program.terms, decl)
}

/// Only a negative answer may leave arguments open: no further entries for this pattern.
fn ledger_atom(t: &mut Tokens) -> LResult<(Atom, bool)> {
    if !t.accept("not") {
        return Ok((ground(&parse_valued_atom(t)?, &t.where_)?, false));
    }
    let mut atom = parse_atom(t)?;
    for arg in &mut atom.args {
        *arg = Expr::Lit(if arg.is_wild() { Value::Any } else { ground_term(arg, &t.where_)? });
    }
    Ok((atom, true))
}

/// assume NAME(values) [= value] [because "why"]: a value for a stub.
fn parse_assume(block: &[Line], program: &mut Program) -> LResult<()> {
    let mut t = joined(block, true, true)?;
    let (atom, negative) = ledger_atom(&mut t)?;
    let because = if t.accept("because") { parse_string(&mut t)? } else { String::new() };
    t.end()?;
    let entries = if negative { &mut program.denials } else { &mut program.assumptions };
    entries.push(Event { atom, on: None, attested: vec![], where_: t.where_.clone(), because: Some(because) });
    Ok(())
}

fn parse_judgment(block: &[Line], source: &Source, program: &mut Program) -> LResult<()> {
    let clauses = ["answered", "open", "settled"];
    let mut head = head_lines(block, &clauses)?;
    let (atom, types, value_type) = parse_declared(&mut head, source, true)?;
    let question = parse_string(&mut head)?;
    let question = braces().replace_all(&question, |m: &regex::Captures| format!("{{{}}}", names::normal(&m[1])))
        .to_string();
    head.end()?;
    let mut parts: IndexMap<String, Expr> = IndexMap::new();
    for line in &block[1..] {
        if !clauses.contains(&word(&line.text)) {
            continue;
        }
        let mut t = Tokens::new(&line.text, &line.where_, false)?;
        let key = format!("{} {}", t.next().1, t.next().1);
        if !["answered by", "open to", "settled by"].contains(&key.as_str()) {
            return Err(LangError::at(&line.where_, format!("{}: expected answered by, open to or settled by",
                text::repr(&key))));
        }
        let e = parse_factor(&mut t)?;
        parts.insert(key, e);
        t.end()?;
    }
    for key in ["answered by", "open to", "settled by"] {
        if !parts.contains_key(key) {
            return Err(LangError::at(&block[0].where_, format!("a judgment needs {}", text::repr(key))));
        }
    }
    let types = with_parties(types, &atom, &parts.values().collect::<Vec<_>>());
    let mut decl = Decl::new(atom, block[0].where_.clone(), types, value_type);
    decl.question = question;
    decl.answered_by = parts["answered by"].clone();
    decl.open_to = parts["open to"].clone();
    decl.settled_by = parts["settled by"].clone();
    declare(&mut program.judgments, decl)
}

fn is_http(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}

/// A declaration's lines but its `cites`, and those: a declaration has no label to be a place, so
/// each names one.
fn declared_cites(block: &[Line], index: usize) -> LResult<(Vec<Line>, Vec<Cite>)> {
    let mut lines = vec![block[0].clone()];
    let mut cites = vec![];
    let mut depth = 0i32;
    let count = |text: &str, depth: &mut i32| {
        let mut quoted = false;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if quoted {
                if c == '"' {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                    } else {
                        quoted = false;
                    }
                }
            } else if c == '"' {
                quoted = true;
            } else if c == '(' {
                *depth += 1;
            } else if c == ')' {
                *depth -= 1;
            }
        }
    };
    count(&block[0].text, &mut depth);
    for line in &block[1..] {
        if depth > 0 || word(&line.text) != "cites" {
            count(&line.text, &mut depth);
            lines.push(line.clone());
            continue;
        }
        let c = parse_cite(rest(&line.text), "", index, &line.where_)?;
        if c.document.is_empty() && c.place.is_empty() {
            return Err(LangError::at(&line.where_, format!("a {} has no label to be a place: cites names the \
                place its words are in, as cites 62(a) \"words\"", word(&block[0].text))));
        }
        cites.push(c);
    }
    Ok((lines, cites))
}

/// cites [DOCUMENT] [PLACE] ["WORDS"]: the words are in the place, or in the place the label
/// names. A place alone is read as the file's labels are; a word with an @ is a document alone.
pub(crate) fn parse_cite(text: &str, own: &str, source: usize, place_: &Where) -> LResult<Cite> {
    let mut bare: Vec<String> = vec![];
    let mut text = text;
    while !text.is_empty() && !text.starts_with('"') && bare.len() < 2 {
        bare.push(names::normal(word(text)));
        text = rest(text);
    }
    let (document, mut place) = match &bare[..] {
        [d, p] => (d.clone(), p.clone()),
        [d] if d.contains('@') => (d.clone(), String::new()),
        [p] => (String::new(), p.clone()),
        _ => (String::new(), String::new()),
    };
    if !document.is_empty() && !cite::looks_like_code(&document) {
        return Err(LangError::at(place_, format!("cites names a document, then a place in it; {} is not a \
            document's code, such as USC26 or RCW@2023", text::repr(&document))));
    }
    if document.is_empty() && place.is_empty() && text.is_empty() {
        return Err(LangError::at(place_, "cites needs a place, the words in quotes, or both"));
    }
    if document.is_empty() && place.is_empty() {
        place = own.to_string();
    }
    let mut t = Tokens::new(text, place_, false)?;
    let words = text::split(&parse_optional_string(&mut t)?).join(" ");
    t.end()?;
    if !text.is_empty() && words.is_empty() {
        return Err(LangError::at(place_, "cites quotes words, and \"\" has none"));
    }
    Ok(Cite { document, place, words, ruleset: source, where_: place_.clone() })
}

pub(crate) fn is_word_char(c: char) -> bool {
    c == '_' || {
        let cat = text::category(c);
        cat.starts_with('L') || cat.starts_with('N')
    }
}

/// A row, and after it what follows each `cites` written outside quotes.
pub fn split_cites(text: &str) -> Vec<String> {
    let mut parts = vec![];
    let mut start = 0;
    let mut quoted = false;
    let mut i = 0;
    while i < text.len() {
        let c = text[i..].chars().next().unwrap();
        if c == '"' {
            quoted = !quoted;
            i += 1;
            continue;
        }
        if text[i..].starts_with("cites") {
            let before = text[..i].chars().next_back();
            let after = text[i + 5..].chars().next();
            let edge = |x: Option<char>| x.map(|c| is_word_char(c) || c == '-').unwrap_or(false);
            if !edge(before) && !edge(after) {
                if !quoted {
                    parts.push(text::strip(&text[start..i]).to_string());
                    start = i + 5;
                }
                i += 5;
                continue;
            }
        }
        i += c.len_utf8();
    }
    parts.push(text::strip(&text[start..]).to_string());
    parts
}

/// The label and gloss on a block's first line: `rule LABEL "gloss"`.
fn parse_labelled(block: &[Line], kind: &str) -> LResult<(String, String)> {
    let (label, gloss) = partition_space(rest(&block[0].text));
    if label.is_empty() {
        return Err(LangError::at(&block[0].where_, format!("a {} needs a label", kind)));
    }
    let mut t = Tokens::new(gloss, &block[0].where_, false)?;
    let gloss = parse_optional_string(&mut t)?;
    t.end()?;
    Ok((names::normal(label), gloss))
}

/// `source "ADDRESS"`: where the text is published, if its documents do not say.
/// source "URL", or source DOCUMENT[@EDITION] PLACE: where the text a rule encodes is published,
/// where its label does not say.
fn parse_source(line: &Line) -> LResult<String> {
    let text = rest(&line.text);
    if !text.starts_with('"') {
        let words = text::split(text);
        return match &words[..] {
            [d, p] if cite::looks_like_code(d) => Ok(format!("{} {}", names::normal(d), names::normal(p))),
            _ => Err(LangError::at(&line.where_, "a source is an http or https address in quotes, or a \
                document and a place in it: source USC26@2018 45E(b)(1)")),
        };
    }
    let mut t = Tokens::new(text, &line.where_, false)?;
    let address = parse_string(&mut t)?;
    t.end()?;
    if !is_http(&address) {
        return Err(LangError::at(&line.where_, "a source is an http or https address"));
    }
    Ok(address)
}

/// A source that names a document and a place in it, as a cite of them without words.
pub fn source_cite(source: &str, ruleset: usize, where_: &Where) -> Option<Cite> {
    if source.is_empty() || is_http(source) {
        return None;
    }
    let (document, place) = source.split_once(' ')?;
    Some(Cite { document: document.to_string(), place: place.to_string(), words: String::new(), ruleset, where_: where_.clone() })
}

fn parse_rule(block: &[Line], index: usize, program: &mut Program) -> LResult<()> {
    let source = &program.sources[index];
    let place = block[0].where_.clone();
    let (label, gloss) = parse_labelled(block, "rule")?;
    let qualified: Rc<str> = format!("{}/{}", source.name, label).into();
    let (mut head, mut key, mut due, mut at): (Option<Atom>, Option<Atom>, Option<Expr>, Option<Expr>) =
        (None, None, None, None);
    let mut targets: Vec<Rc<str>> = vec![];
    let mut overrides_all = false;
    let mut body: Vec<Premise> = signatures(source);
    let mut periods = vec![];
    let (mut waivable, mut in_body) = (false, false);
    let mut cited = String::new();
    let mut cites = vec![];
    let (mut under, mut conditions) = (0, 0);
    for line in &block[1..] {
        let kw = word(&line.text);
        if in_body && !["from", "until", "source"].contains(&kw) {
            if line.indent <= under {
                return Err(LangError::at(&line.where_, "a condition is indented under `when`"));
            }
            let mut lit = parse_literal(&mut Tokens::new(&line.text, &line.where_, false)?)?;
            if let Premise::Scoped(_, scope) = &mut lit {
                scope.without.rules = scope.without.rules.iter().map(|l| qualify(l, source)).collect();
            }
            body.push(lit);
            conditions += 1;
        } else if kw == "when" {
            if !rest(&line.text).is_empty() {
                return Err(LangError::at(&line.where_, "`when` goes on a line of its own, with the conditions \
                    indented under it"));
            }
            in_body = true;
            under = line.indent;
        } else if kw == "overrides" {
            let words = text::split(rest(&line.text));
            if words == ["all"] {
                overrides_all = true;
            } else {
                if words.contains(&"all") {
                    return Err(LangError::at(&line.where_, "write `overrides all` on its own, or name the rules it overrides"));
                }
                for x in words {
                    targets.push(qualify(&names::normal(x), source));
                }
            }
        } else if kw == "waivable" {
            waivable = true;
        } else if kw == "cites" {
            cites.push(parse_cite(rest(&line.text), &label, index, &line.where_)?);
        } else if kw == "source" {
            cited = parse_source(line)?;
        } else if kw == "disapplies" {
            let (label_text, tail) = partition_space(rest(&line.text));
            let mut t = Tokens::new(tail, &line.where_, false)?;
            t.expect("for")?;
            key = Some(parse_atom(&mut t)?);
            t.end()?;
            if label_text == "all" {
                overrides_all = true;
            } else {
                targets.push(qualify(&names::normal(label_text), source));
            }
        } else if kw == "from" || kw == "until" {
            // in force:  from DATE [until DATE] [at WHEN]
            let mut t = Tokens::new(&line.text, &line.where_, false)?;
            let start = if t.accept("from") { Some(parse_date(&mut t)?) } else { None };
            let end = if t.accept("until") { Some(parse_date(&mut t)?) } else { None };
            t.expect("at")?;
            at = Some(parse_expr(&mut t)?);
            t.end()?;
            periods.push((start, end));
        } else {
            if head.is_some() || key.is_some() {
                return Err(LangError::at(&line.where_, "a rule has one conclusion"));
            }
            let mut t = Tokens::new(&line.text, &line.where_, false)?;
            let mut h = parse_atom(&mut t)?;
            if t.accept("=") {
                h.value = if t.accept("unencoded") { Expr::Unencoded } else { parse_expr(&mut t)? };
            }
            if t.accept("due") {
                due = Some(parse_expr(&mut t)?);
            }
            t.end()?;
            key = Some(Atom { pred: h.pred.clone(), args: h.args.clone(), value: Expr::Implicit });
            head = Some(h);
        }
    }
    if in_body && conditions == 0 {
        return Err(LangError::at(&place, format!("rule {} has `when` and no conditions", label)));
    }
    let Some(key) = key else {
        return Err(LangError::at(&place, format!("rule {} concludes nothing", label)));
    };
    if head.is_none() && targets.is_empty() && !overrides_all {
        return Err(LangError::at(&place, format!("rule {} concludes nothing", label)));
    }
    if &*key.pred == "owes" && head.is_some() && due.is_none() {
        return Err(LangError::at(&place, "an obligation needs a due date"));
    }
    program.rules.push(Rule {
        label: qualified, gloss, head, key, targets, overrides_all, body, due, periods, at, waivable, ruleset: index,
        where_: place, source: cited, cites,
    });
    Ok(())
}

/// The first line of a contradiction or an exclusion, and its cites and source.
fn parse_cited(block: &[Line], index: usize, kind: &str)
    -> LResult<(String, String, Vec<Cite>, String, Vec<Line>)> {
    let (label, gloss) = parse_labelled(block, kind)?;
    let mut cites = vec![];
    let mut cited = String::new();
    let mut left = vec![];
    for line in &block[1..] {
        let kw = word(&line.text);
        if kw == "cites" {
            cites.push(parse_cite(rest(&line.text), &label, index, &line.where_)?);
        } else if kw == "source" {
            cited = parse_source(line)?;
        } else {
            left.push(line.clone());
        }
    }
    Ok((label, gloss, cites, cited, left))
}

fn parse_contradiction(block: &[Line], index: usize, program: &mut Program) -> LResult<()> {
    let (label, gloss, cites, cited, lines) = parse_cited(block, index, "contradiction")?;
    let place = &block[0].where_;
    if lines.is_empty() || word(&lines[0].text) != "when" || !rest(&lines[0].text).is_empty() {
        return Err(LangError::at(place, format!("contradiction {}: `when` goes on a line of its own, with the \
            premises that cannot all be so indented under it", label)));
    }
    let mut body = vec![];
    for line in &lines[1..] {
        if line.indent <= lines[0].indent {
            return Err(LangError::at(&line.where_, "a premise is indented under `when`"));
        }
        let lit = parse_literal(&mut Tokens::new(&line.text, &line.where_, false)?)?;
        if let Premise::Scoped(..) = lit {
            return Err(LangError::at(&line.where_, "a contradiction must refer to the actual premises"));
        }
        if let Premise::Not(..) = lit {
            return Err(LangError::at(&line.where_, format!("contradiction {} rests on what is not so: a \
                contradiction is of what is so, and `not` would make one of what nobody has said yet", label)));
        }
        body.push(lit);
    }
    let mut reads = false;
    for lit in &body {
        lit_reads(lit, &mut |_, _| reads = true);
    }
    if !reads {
        return Err(LangError::at(place, format!("contradiction {} reads nothing", label)));
    }
    let name = &program.sources[index].name;
    program.contradictions.push(Contradiction {
        label: format!("{}/{}", name, label).into(), gloss, body, ruleset: index, where_: place.clone(),
        source: cited, cites,
    });
    Ok(())
}

fn parse_exclusive(block: &[Line], index: usize, program: &mut Program) -> LResult<()> {
    let (label, gloss, cites, cited, lines) = parse_cited(block, index, "exclusion")?;
    let place = &block[0].where_;
    let mut atoms = vec![];
    for line in &lines {
        let mut t = Tokens::new(&line.text, &line.where_, false)?;
        atoms.push(parse_valued_atom(&mut t)?);
        t.end()?;
    }
    if atoms.len() < 2 {
        return Err(LangError::at(place, format!("exclusive {} names fewer than two things to keep apart", label)));
    }
    let qualified: Rc<str> = format!("{}/{}", program.sources[index].name, label).into();
    for i in 0..atoms.len() {
        for b in &atoms[i + 1..] {
            program.contradictions.push(Contradiction {
                label: qualified.clone(), gloss: gloss.clone(),
                body: vec![Premise::Atom(atoms[i].clone()), Premise::Atom(b.clone())],
                ruleset: index, where_: place.clone(), source: cited.clone(), cites: cites.clone(),
            });
        }
    }
    Ok(())
}

/// A contract binds nobody until each of its parties has signed it.
fn signatures(source: &Source) -> Vec<Premise> {
    source.parties.iter().map(|p| Premise::Atom(Atom::new("signed",
        vec![Expr::Lit(Value::sym(&source.name)), Expr::Lit(p.clone())]))).collect()
}

/// A published table: one rule for each row, with the first line saying what a row means.
fn parse_table(block: &[Line], index: usize, program: &mut Program) -> LResult<()> {
    let mut block: Vec<Line> = block.to_vec();
    let place = block[0].where_.clone();
    let (label, gloss) = partition_space(rest(&block[0].text));
    let label = names::normal(label);
    let mut gloss_t = Tokens::new(gloss, &place, false)?;
    let gloss = parse_optional_string(&mut gloss_t)?;
    let mut table_gap = false;
    let mut table_otherwise: Option<Expr> = None;
    if gloss_t.accept("otherwise") {
        if gloss_t.accept("unencoded") {
            table_gap = true;
        } else {
            table_otherwise = Some(parse_expr(&mut gloss_t)?);
        }
    }
    gloss_t.end()?;
    let mut whole = vec![]; // what the table as a whole cites
    while block.len() > 1 && word(&block[1].text) == "cites" {
        whole.push(parse_cite(rest(&block[1].text), &label, index, &block[1].where_)?);
        block.remove(1);
    }
    if block.len() < 2 {
        return Err(LangError::at(&place, "a table needs a line saying what its rows mean"));
    }
    // Pattern line: pred(arg1, ...) [= Val], with at most one `from`/`above Col` range column
    // and at most one `one of (v1, v2, ...)` column whose choices each take a value cell per row.
    let mut t = Tokens::new(&block[1].text, &block[1].where_, false)?;
    let pred = t.expect_kind("name")?;
    if reserved(&pred) {
        return Err(t.error(format!("{} is a word of the language, not a predicate", pred)));
    }
    t.expect("(")?;
    let mut meaning_args: Vec<Expr> = vec![];
    let mut range: Option<(bool, Rc<str>)> = None;
    let mut pivot: Option<(usize, Vec<Value>)> = None;
    if !t.at(&[")"]) {
        loop {
            if t.peek() == ("name", "one") && t.peek_at(1) == ("name", "of") {
                if pivot.is_some() {
                    return Err(LangError::at(&block[1].where_, "a table has at most one column of choices"));
                }
                t.next();
                t.expect("of")?;
                t.expect("(")?;
                let mut choices: Vec<Value> = vec![];
                if !t.at(&[")"]) {
                    loop {
                        let e = parse_expr(&mut t)?;
                        let v = ground_term(&e, &block[1].where_)?;
                        if choices.contains(&v) {
                            return Err(LangError::at(&block[1].where_, "a choice is named twice"));
                        }
                        choices.push(v);
                        if !t.accept(",") {
                            break;
                        }
                    }
                }
                t.expect(")")?;
                if choices.len() < 2 {
                    return Err(LangError::at(&block[1].where_, "one of (...) needs at least two choices"));
                }
                pivot = Some((meaning_args.len(), choices));
                meaning_args.push(Expr::Lit(Value::Any));
            } else if t.at(&["from", "above"]) {
                let above = t.next().1 == "above";
                if range.is_some() {
                    return Err(LangError::at(&block[1].where_, "a table has one column of ranges"));
                }
                let col = t.expect_kind("name")?;
                if reserved(&col) || col == "_" {
                    return Err(t.error(format!("expected a column name, found {}", text::repr(&col))));
                }
                let name: Rc<str> = col.into();
                range = Some((above, name.clone()));
                meaning_args.push(Expr::Var(name));
            } else {
                meaning_args.push(parse_expr(&mut t)?);
            }
            if !t.accept(",") {
                break;
            }
        }
    }
    t.expect(")")?;
    let meaning_value = if t.accept("=") { parse_expr(&mut t)? } else { Expr::Implicit };
    t.end()?;
    let meaning = Atom { pred: pred.into(), args: meaning_args, value: meaning_value };
    if pivot.is_some() && !matches!(meaning.value, Expr::Var(_)) {
        return Err(LangError::at(&block[1].where_, "a table with a column of choices needs a value column, such as `= V`"));
    }
    let columns: Vec<Rc<str>> = meaning.args.iter().chain([&meaning.value])
        .filter_map(|x| x.var_name().cloned()).collect();
    let key_cols = if matches!(meaning.value, Expr::Var(_)) { columns.len() - 1 } else { columns.len() };
    let expected_cells = match &pivot {
        Some((_, choices)) => key_cols + choices.len(),
        None => columns.len(),
    };
    // the column of ranges: its place among the cells, and among the arguments
    let range_col: Option<(usize, usize, bool)> = match &range {
        None => None,
        Some((above, name)) => {
            let cell = columns.iter().position(|c| c == name);
            let arg = meaning.args.iter().position(|a| a.var_name() == Some(name));
            match (cell, arg) {
                (Some(c), Some(a)) => Some((c, a, *above)),
                _ => return Err(LangError::at(&block[1].where_, format!("{} is not an argument of {} to range over",
                    name, meaning.pred))),
            }
        }
    };
    let mut ranged: Vec<Ranged> = vec![]; // rule, the others, start, end
    let mut seen: Vec<(Vec<Expr>, Where)> = vec![];
    let mut shared: Vec<(Vec<Cite>, Option<Where>)> = vec![]; // what the rows from here on cite
    let source_name = program.sources[index].name.clone();
    let sigs = signatures(&program.sources[index]);
    for line in &block[2..] {
        if word(&line.text) == "cites" {
            let c = parse_cite(rest(&line.text), &label, index, &line.where_)?;
            match shared.last_mut() {
                Some(last) if last.1.is_none() => last.0.push(c),
                _ => shared.push((vec![c], None)),
            }
            continue;
        }
        if word(&line.text) == "otherwise" {
            if table_gap || table_otherwise.is_some() {
                return Err(LangError::at(&line.where_, format!("{} is given a value otherwise twice", meaning.pred)));
            }
            let mut ot = Tokens::new(rest(&line.text), &line.where_, false)?;
            if ot.accept("unencoded") {
                table_gap = true;
            } else {
                table_otherwise = Some(parse_expr(&mut ot)?);
            }
            ot.end()?;
            continue;
        }
        if word(&line.text) != "row" {
            return Err(LangError::at(&line.where_, "expected a row, otherwise, or cites for the rows after it"));
        }
        if let Some(last) = shared.last_mut() {
            if last.1.is_none() {
                last.1 = Some(line.where_.clone()); // the cites lines before this row are done
            }
        }
        let split = split_cites(rest(&line.text));
        let mut cites = vec![];
        for c in &split[1..] {
            cites.push(parse_cite(c, &label, index, &line.where_)?);
        }
        if let Some(last) = shared.last() {
            let mut all = last.0.clone();
            all.extend(cites);
            cites = all;
        }
        let mut t = Tokens::new(&split[0], &line.where_, true)?;
        let mut values = vec![];
        let mut end: Option<Value> = None;
        while t.peek_kind() != "end" {
            let in_value_cell = matches!(meaning.value, Expr::Var(_)) && values.len() >= key_cols;
            if in_value_cell && t.accept("unencoded") {
                values.push(Expr::Unencoded); // the value for these is law not encoded yet
                continue;
            }
            if range_col.map(|(c, _, _)| c) == Some(values.len()) && t.accept("..") {
                // ..B: all before B, and B too
                end = Some(ground_term(&parse_term(&mut t)?, &line.where_)?);
                values.push(Expr::Lit(Value::Any));
                continue;
            }
            let cell = parse_term(&mut t)?; // a value, or one written as 1/6
            if range_col.map(|(c, _, _)| c) == Some(values.len()) {
                // A, from A to the next row's start; A..B, to B and B too
                if cell.is_wild() {
                    return Err(LangError::at(&line.where_, "a row of a column of ranges starts somewhere, not at _"));
                }
                let start = ground_term(&cell, &line.where_)?;
                let start = match start {
                    Value::Span(a, b) => {
                        end = Some(Value::Date(b));
                        Value::Date(a)
                    }
                    other => {
                        if t.accept("..") {
                            end = Some(ground_term(&parse_term(&mut t)?, &line.where_)?);
                        }
                        other
                    }
                };
                values.push(Expr::Lit(start));
                continue;
            }
            values.push(if cell.is_wild() { Expr::Lit(Value::Any) } else { Expr::Lit(ground_term(&cell, &line.where_)?) });
        }
        if values.len() != expected_cells {
            return Err(LangError::at(&line.where_, format!("{} value(s) for {} column(s)", values.len(), expected_cells)));
        }
        let fill_key = |x: &Expr| -> LResult<Expr> {
            match x {
                Expr::Var(n) => Ok(values[columns.iter().position(|c| c == n).unwrap()].clone()),
                Expr::Unencoded => Ok(Expr::Unencoded),
                other => Ok(Expr::Lit(ground_term(other, &line.where_)?)),
            }
        };
        let mut entries: Vec<(Vec<Expr>, Expr)> = vec![];
        match &pivot {
            None => {
                let args: Vec<Expr> = meaning.args.iter().map(fill_key).collect::<LResult<_>>()?;
                let value = fill_key(&meaning.value)?;
                entries.push((args, value));
            }
            Some((pivot_arg, choices)) => {
                for (k, choice) in choices.iter().enumerate() {
                    let mut args = Vec::with_capacity(meaning.args.len());
                    for (j, a) in meaning.args.iter().enumerate() {
                        if j == *pivot_arg {
                            args.push(Expr::Lit(choice.clone()));
                        } else {
                            args.push(fill_key(a)?);
                        }
                    }
                    entries.push((args, values[key_cols + k].clone()));
                }
            }
        }
        let mut all = whole.clone();
        all.extend(cites);
        for (args, value) in entries {
            if value == Expr::Lit(Value::Any) {
                return Err(LangError::at(&line.where_, "_ stands for any value of an argument, not of the value"));
            }
            if let Some((_, w)) = seen.iter().find(|(a, _)| *a == args) {
                return Err(LangError::at(&line.where_, format!("the same row as {}", w)));
            }
            seen.push((args.clone(), line.where_.clone()));
            if let Some((_, a, _)) = range_col {
                let mut others = args.clone();
                let Expr::Lit(start) = others.remove(a) else { unreachable!() };
                let start = if start.is_any() { None } else { Some(start) };
                ranged.push((program.rules.len(), others, start, end.clone(), line.where_.clone()));
            }
            let head = Atom { pred: meaning.pred.clone(), args: args.clone(), value };
            program.rules.push(Rule {
                label: format!("{}/{}", source_name, label).into(), gloss: gloss.clone(),
                key: Atom { pred: meaning.pred.clone(), args, value: Expr::Implicit }, head: Some(head),
                targets: vec![], overrides_all: false, body: sigs.clone(), due: None, periods: vec![], at: None,
                waivable: false, ruleset: index, where_: line.where_.clone(), source: String::new(), cites: all.clone(),
            });
        }
    }
    if let Some((_, col, above)) = range_col {
        let ranges = program.ranges.entry(meaning.pred.clone()).or_insert_with(|| Ranges { col, above, ..Default::default() });
        if ranges.col != col || ranges.above != above {
            return Err(LangError::at(&block[1].where_, format!("{} ranges over another column elsewhere", meaning.pred)));
        }
        bound_rows(ranges, &ranged)?;
    }
    if table_gap {
        program.gap_tables.insert(meaning.pred.clone(), if gloss.is_empty() { label } else { gloss });
    }
    if let Some(expr) = table_otherwise {
        validate_otherwise(&expr, &meaning, &place)?;
        if program.table_otherwise.contains_key(&meaning.pred) {
            return Err(LangError::at(&place, format!("{} is given a value otherwise twice", meaning.pred)));
        }
        program.table_otherwise.insert(meaning.pred.clone(), (meaning.clone(), expr, place));
    }
    Ok(())
}

/// Where each row of a column of ranges holds: to the end it gives, or else up to the next row's start
/// among the rows for the same other values. Rows that overlap are refused.
type Ranged = (usize, Vec<Expr>, Option<Value>, Option<Value>, Where);

fn bound_rows(ranges: &mut Ranges, rows: &[Ranged]) -> LResult<()> {
    let mut groups: Vec<(&Vec<Expr>, Vec<usize>)> = vec![];
    for (i, row) in rows.iter().enumerate() {
        match groups.iter_mut().find(|(o, _)| **o == row.1) {
            Some(g) => g.1.push(i),
            None => groups.push((&row.1, vec![i])),
        }
    }
    let less = |a: &Value, b: &Value, w: &Where| -> LResult<bool> {
        match compare("<", a, b) {
            Ok(t) => Ok(t == Tri::True),
            Err(e) => Err(LangError::at(w, e.to_string())),
        }
    };
    for (_, mut members) in groups {
        let mut sort_error = None;
        members.sort_by(|x, y| match (&rows[*x].2, &rows[*y].2) {
            (None, _) => std::cmp::Ordering::Less, // only one row of a group can start nowhere
            (_, None) => std::cmp::Ordering::Greater,
            (Some(a), Some(b)) => match compare("<", a, b) {
                Ok(Tri::True) => std::cmp::Ordering::Less,
                Ok(_) => std::cmp::Ordering::Greater,
                Err(e) => {
                    sort_error = Some((e, rows[*y].4.clone()));
                    std::cmp::Ordering::Equal
                }
            },
        });
        if let Some((e, w)) = sort_error {
            return Err(LangError::at(&w, e.to_string()));
        }
        for (k, &i) in members.iter().enumerate() {
            let (rule, _, start, end, w) = &rows[i];
            let next = members.get(k + 1).map(|&j| &rows[j]);
            if let (Some(e), Some(s)) = (end, start) {
                if less(e, s, w)? {
                    return Err(LangError::at(w, format!("a row's range ends at {}, before it starts", show(e))));
                }
            }
            let bound_end = match (end, next) {
                (Some(e), Some(n)) => {
                    // within its own end: the next may start just after it, but not at or before it
                    let ns = n.2.as_ref().unwrap();
                    let overlaps = if ranges.above { less(ns, e, &n.4)? } else { !less(e, ns, &n.4)? };
                    if overlaps {
                        return Err(LangError::at(&n.4, format!("this row's range overlaps that at {}", w)));
                    }
                    Some((e.clone(), true))
                }
                (Some(e), None) => Some((e.clone(), true)),
                (None, Some(n)) => Some((n.2.clone().unwrap(), ranges.above)),
                (None, None) => None,
            };
            ranges.rows.insert(*rule, Bounds { start: start.clone(), end: bound_end });
        }
    }
    Ok(())
}

pub fn qualify(label: &str, source: &Source) -> Rc<str> {
    // Legal citations use parentheses, not slashes, so a slash means another ruleset.
    if label.contains('/') { label.into() } else { format!("{}/{}", source.name, label).into() }
}

fn parse_attested(t: &mut Tokens) -> LResult<Vec<(Value, String)>> {
    let mut attested = vec![];
    loop {
        let who = parse_factor(t)?;
        let how = if t.accept("via") { parse_string(t)? } else { String::new() };
        attested.push((ground_term(&who, &t.where_)?, how));
        if !t.accept(",") {
            break;
        }
    }
    Ok(attested)
}

fn parse_event(block: &[Line], program: &mut Program) -> LResult<()> {
    let mut t = joined(block, true, true)?;
    let (atom, negative) = ledger_atom(&mut t)?;
    t.expect("on")?;
    let on = parse_date(&mut t)?;
    t.expect("attested")?;
    t.expect("by")?;
    let attested = parse_attested(&mut t)?;
    t.end()?;
    let entries = if negative { &mut program.denials } else { &mut program.events };
    entries.push(Event { atom, on: Some(on), attested, where_: t.where_.clone(), because: None });
    Ok(())
}

/// A reader of comma-separated values, as spreadsheets write them: the cells of each record, and
/// the line it ends on.
pub fn read_csv(text: &str) -> Vec<(Vec<String>, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    let mut line = 0;
    while i < chars.len() {
        let mut row: Vec<String> = vec![];
        let mut cell = String::new();
        let mut quoted = false; // inside quotes
        let mut was_quoted = false;
        let mut any = false;
        loop {
            if i >= chars.len() {
                if any || !cell.is_empty() || was_quoted || !row.is_empty() {
                    row.push(std::mem::take(&mut cell));
                }
                line += 1;
                break;
            }
            let c = chars[i];
            if quoted {
                if c == '"' {
                    if i + 1 < chars.len() && chars[i + 1] == '"' {
                        cell.push('"');
                        i += 2;
                        continue;
                    }
                    quoted = false;
                    i += 1;
                    continue;
                }
                if c == '\n' || (c == '\r') {
                    if c == '\r' && i + 1 < chars.len() && chars[i + 1] == '\n' {
                        cell.push('\r');
                        cell.push('\n');
                        i += 2;
                    } else {
                        cell.push(c);
                        i += 1;
                    }
                    line += 1;
                    continue;
                }
                cell.push(c);
                i += 1;
                continue;
            }
            match c {
                ',' => {
                    row.push(std::mem::take(&mut cell));
                    was_quoted = false;
                    any = true;
                    i += 1;
                }
                '"' if cell.is_empty() && !was_quoted => {
                    quoted = true;
                    was_quoted = true;
                    i += 1;
                }
                '\r' | '\n' => {
                    i += 1;
                    if c == '\r' && i < chars.len() && chars[i] == '\n' {
                        i += 1;
                    }
                    line += 1;
                    if any || !cell.is_empty() || was_quoted {
                        row.push(std::mem::take(&mut cell));
                    }
                    break;
                }
                _ => {
                    cell.push(c);
                    i += 1;
                }
            }
        }
        out.push((row, line));
    }
    out
}

/// events NAME from "file.csv" [on DATE | on COLUMN] attested by who [via "how"], ...: an event
/// for each row of a CSV file.
fn parse_events(block: &[Line], program: &mut Program) -> LResult<()> {
    let mut t = joined(block, true, true)?;
    let pred = t.expect_kind("name")?;
    let Some(decl) = program.facts.get(pred.as_str()).cloned() else {
        return Err(t.error(format!("{} is not a fact declared in a file this one uses", pred)));
    };
    t.expect("from")?;
    let dir = block[0].where_.path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
    let path = fs::resolve(&dir.join(parse_string(&mut t)?));
    let (mut on, mut day_column) = (None, None);
    if t.accept("on") {
        if t.peek_kind() == "name" {
            day_column = Some(t.next().1);
        } else {
            on = Some(parse_date(&mut t)?);
        }
    }
    t.expect("attested")?;
    t.expect("by")?;
    let attested = parse_attested(&mut t)?;
    t.end()?;

    let params: Vec<Option<String>> = decl.atom.args.iter().map(|a| a.var_name().map(|n| n.to_string())).collect();
    let unique: HashSet<&Option<String>> = params.iter().collect();
    if params.iter().any(|p| p.is_none()) || unique.len() < params.len() {
        return Err(t.error(format!("{}'s declaration does not name each argument once, so no column can say \
            which is which", pred)));
    }
    let params: Vec<String> = params.into_iter().map(|p| p.unwrap()).collect();
    let mut kinds: Vec<Option<Type>> = if decl.types.is_empty() { vec![None; params.len()] } else { decl.types.clone() };
    let valued = matches!(decl.atom.value, Expr::Var(_));
    let mut columns = params.clone();
    if let Expr::Var(n) = &decl.atom.value {
        columns.push(n.to_string());
        kinds.push(decl.value_type.clone());
    }
    if let Some(d) = &day_column {
        if !columns.contains(d) {
            return Err(t.error(format!("{} is not a column for {}: {}", d, pred, columns.join(", "))));
        }
    }
    if on.is_none() && day_column.is_none() {
        columns.push("on".into());
        kinds.push(Some(Type::of("date")));
        day_column = Some("on".into());
    }
    if !fs::exists(&path) {
        return Err(t.error(format!("no such file: {}", path.display())));
    }
    let text = fs::read_to_string(&path).map_err(|e| t.error(e.to_string()))?;
    let mut rows = read_csv(&text).into_iter();
    let header: Vec<String> = rows.next().map(|r| r.0).unwrap_or_default().iter()
        .map(|h| text::strip(h).to_string()).collect();
    let first = Where::at(&path, 1);
    let mut a = header.clone();
    a.sort();
    let mut b = columns.clone();
    b.sort();
    if a != b {
        let missing: Vec<&str> = columns.iter().filter(|c| !header.contains(c)).map(|s| s.as_str()).collect();
        let extra: Vec<&str> = header.iter().filter(|h| !columns.contains(h)).map(|s| s.as_str()).collect();
        let mut text = format!("the columns for {} are {}", pred, columns.join(", "));
        if !missing.is_empty() {
            text += &format!("; missing {}", missing.join(", "));
        }
        if !extra.is_empty() {
            text += &format!("; not one of them: {}", extra.join(", "));
        }
        return Err(LangError::at(&first, text));
    }
    let order: Vec<usize> = columns.iter().map(|c| header.iter().position(|h| h == c).unwrap()).collect();
    let day_column = day_column.unwrap_or_default();
    for (row, line) in rows {
        let place = Where::at(&path, line);
        if !row.iter().any(|c| !text::strip(c).is_empty()) {
            continue;
        }
        if row.len() != header.len() {
            return Err(LangError::at(&place, format!("{} cells, and {} columns", row.len(), header.len())));
        }
        let mut values = vec![];
        for (i, kind) in order.iter().zip(&kinds) {
            values.push(cell_value(&row[*i], kind.as_ref(), &place)?);
        }
        let day = match on {
            Some(d) => Value::Date(d),
            None => values[columns.iter().position(|c| *c == day_column).unwrap()].clone(),
        };
        if day_column == "on" {
            values.pop();
        }
        let Value::Date(day) = day else {
            return Err(LangError::at(&place, format!("on is a date, not {}", show(&day))));
        };
        let value = if valued { values.pop().unwrap() } else { Value::Bool(true) };
        program.events.push(Event {
            atom: Atom { pred: pred.as_str().into(), args: values.into_iter().map(Expr::Lit).collect(), value: Expr::Lit(value) },
            on: Some(day), attested: attested.clone(), where_: place, because: None,
        });
    }
    Ok(())
}

/// A cell of a CSV file of events: written as in an event, a plain number being an amount in the
/// declared unit, and text as it is.
fn cell_value(text: &str, kind: Option<&Type>, place: &Where) -> LResult<Value> {
    let text = text::strip(text);
    if text.is_empty() {
        return Err(LangError::at(place, "an empty cell"));
    }
    if let Some(k) = kind {
        if k.is("text") {
            return Ok(Value::text(text));
        }
    }
    // a plain number or name is read as its one token would be
    let value = if plain_number(text) {
        Value::Num(number(text))
    } else if let Some(name) = plain_name(text).filter(|n| n != "_") {
        seen_at(&name, place);
        match name.as_str() {
            "yes" | "no" => Value::Bool(name == "yes"),
            _ => Value::sym(&name),
        }
    } else {
        let mut t = Tokens::new(text, place, true)?;
        let value = ground_term(&parse_expr(&mut t)?, place)?;
        t.end()?;
        value
    };
    if let (Some(k), Value::Num(n)) = (kind, &value) {
        if k.is("unit") && k.units.len() == 1 && k.units[0].1 == 1 {
            return Ok(Value::Qty(Qty::new(n.clone(), Rc::new(k.units.clone()))));
        }
    }
    Ok(value)
}

/// Digits, with a decimal point and more digits or not: one number token, and nothing else.
fn plain_number(text: &str) -> bool {
    let (whole, frac) = text.split_once('.').unwrap_or((text, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    digits(whole) && digits(frac)
}

/// A name and nothing else, as the tokens read it.
fn plain_name(text: &str) -> Option<String> {
    let first = text.chars().next()?;
    if names::starts_name(first) && names::scan_name(text, 0) == text.len() {
        Some(names::normal(text))
    } else {
        None
    }
}

fn parse_answer(block: &[Line], program: &mut Program) -> LResult<()> {
    let mut t = joined(block, true, true)?;
    let atom = ground(&parse_atom(&mut t)?, &t.where_)?;
    t.expect("is")?;
    let answer = ground_term(&parse_factor(&mut t)?, &t.where_)?; // yes or no, or the value asked for
    t.expect("on")?;
    let on = parse_date(&mut t)?;
    t.expect("by")?;
    let by = ground_term(&parse_factor(&mut t)?, &t.where_)?;
    t.expect("for")?;
    let for_ = ground_term(&parse_factor(&mut t)?, &t.where_)?;
    t.expect("because")?;
    let because = parse_string(&mut t)?;
    t.end()?;
    program.answers.push(Answer { atom, answer, on, by, for_, because, where_: t.where_.clone() });
    Ok(())
}

fn parse_challenge(block: &[Line], program: &mut Program) -> LResult<()> {
    let mut t = joined(block, true, true)?;
    let atom = ground(&parse_atom(&mut t)?, &t.where_)?;
    t.expect("on")?;
    let on = parse_date(&mut t)?;
    t.expect("by")?;
    let by = ground_term(&parse_factor(&mut t)?, &t.where_)?;
    t.expect("because")?;
    let because = parse_string(&mut t)?;
    t.end()?;
    program.challenges.push(Challenge { atom, on, by, because, where_: t.where_.clone() });
    Ok(())
}

fn parse_expect(block: &[Line], program: &mut Program) -> LResult<()> {
    let mut t = joined(block, true, true)?;
    let mut kind = "value";
    if t.accept("no") {
        kind = "none";
    } else if t.accept("asks") {
        kind = "asks";
    } else if t.peek() == ("name", "undecided") && t.peek_at(1) != ("op", "(") {
        t.next();
        kind = "undecided";
    }
    let atom = if kind == "value" { parse_valued_atom(&mut t)? } else { parse_atom(&mut t)? };
    let (mut within, mut words) = (None, String::new());
    if kind == "value" && t.accept("within") {
        within = Some(ground_term(&parse_factor(&mut t)?, &t.where_)?);
    }
    if kind == "undecided" && t.accept("because") {
        words = text::split(&parse_string(&mut t)?).join(" ");
    }
    t.end()?;
    let atom = ground(&atom, &t.where_)?;
    program.expects.push(Expect { kind, atom, where_: t.where_.clone(), within, words });
    Ok(())
}

/// A value, or arithmetic on values such as (1.08 USD / 1 EUR).
pub fn ground_term(term: &Expr, place: &Where) -> LResult<Value> {
    let problem = |e: ValueProblem| LangError::at(place, e.0);
    match term {
        Expr::Lit(v) => Ok(v.clone()),
        Expr::Implicit => Ok(Value::Bool(true)),
        Expr::Bin(op, l, r) => arith(op, &ground_term(l, place)?, &ground_term(r, place)?).map_err(problem),
        Expr::Call(f, args) => {
            let values: Vec<Value> = args.iter().map(|a| ground_term(a, place)).collect::<LResult<_>>()?;
            call(f, &values).map_err(problem)
        }
        _ => Err(LangError::at(place, "expected a plain value here")),
    }
}

pub fn ground(atom: &Atom, place: &Where) -> LResult<Atom> {
    Ok(Atom {
        pred: atom.pred.clone(),
        args: atom.args.iter().map(|a| ground_term(a, place).map(Expr::Lit)).collect::<LResult<_>>()?,
        value: Expr::Lit(ground_term(&atom.value, place)?),
    })
}

const BLOCKS: &[&str] = &["unit", "document", "types", "term", "fact", "judgment", "rule", "table", "event", "events",
    "answer", "challenge", "stub", "assume", "contradiction", "exclusive", "expect"];

fn parse_block(kind: &str, block: Vec<Line>, index: usize, program: &mut Program) -> LResult<()> {
    match kind {
        "unit" => parse_unit(&block),
        "document" => parse_document(&block, index, program),
        "types" => {
            let mut source = program.sources[index].clone();
            parse_types(&block, index, &mut source)?;
            program.sources[index] = source;
            Ok(())
        }
        "term" | "fact" | "judgment" | "stub" => {
            let (block, cites) = declared_cites(&block, index)?;
            let source = program.sources[index].clone();
            match kind {
                "term" => parse_term_decl(&block, &source, program)?,
                "fact" => parse_fact(&block, &source, program)?,
                "judgment" => parse_judgment(&block, &source, program)?,
                _ => parse_stub(&block, &source, program)?,
            }
            let table = match kind {
                "fact" => &mut program.facts,
                "judgment" => &mut program.judgments,
                _ => &mut program.terms,
            };
            if let Some((_, decl)) = table.last_mut() {
                decl.cites = cites;
                for c in &mut decl.defined_at {
                    c.ruleset = index; // its places are read as the file's are
                }
                for ty in decl.types.iter_mut().flatten().chain(decl.value_type.iter_mut()) {
                    stamp_type_cites(ty, index);
                }
            }
            Ok(())
        }
        "rule" => parse_rule(&block, index, program),
        "table" => parse_table(&block, index, program),
        "event" => parse_event(&block, program),
        "events" => parse_events(&block, program),
        "answer" => parse_answer(&block, program),
        "challenge" => parse_challenge(&block, program),
        "assume" => parse_assume(&block, program),
        "contradiction" => parse_contradiction(&block, index, program),
        "exclusive" => parse_exclusive(&block, index, program),
        "expect" => parse_expect(&block, program),
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(&'static str, String)> {
        Tokens::new(text, &Where::words("test"), false).unwrap().items
    }

    #[test]
    fn numbers_group_by_three() {
        assert_eq!(kinds("46, 8"), vec![("num", "46".into()), ("op", ",".into()), ("num", "8".into())]);
        assert_eq!(kinds("1,234.5"), vec![("num", "1,234.5".into())]);
        assert_eq!(kinds("$1,470.50"), vec![("money", "$1,470.50".into())]);
        assert_eq!(kinds("2026-Q3 2026-11 2026-11-05 12.5%"), vec![("period", "2026-Q3".into()),
            ("period", "2026-11".into()), ("date", "2026-11-05".into()), ("pct", "12.5%".into())]);
        assert_eq!(kinds(r#""a""b" x"#), vec![("str", r#""a""b""#.into()), ("name", "x".into())]);
    }

    #[test]
    fn cites_split_outside_quotes() {
        assert_eq!(split_cites(r#"1 2 cites (a) "cites x" cites (b)"#),
            vec!["1 2", r#"(a) "cites x""#, "(b)"]);
        assert_eq!(split_cites("excites cites-x"), vec!["excites cites-x"]);
    }

    #[test]
    fn csv() {
        let rows = read_csv("a,b\n\"x,\"\"y\"\"\",2\r\n\n3,\"multi\nline\"\n");
        assert_eq!(rows[0], (vec!["a".into(), "b".into()], 1));
        assert_eq!(rows[1], (vec!["x,\"y\"".into(), "2".into()], 2));
        assert_eq!(rows[2], (vec![], 3));
        assert_eq!(rows[3], (vec!["3".into(), "multi\nline".into()], 5));
    }
}
