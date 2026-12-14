//! Types on declarations: what each argument and value of a fact, term or judgment may be.
//!
//! ```text
//! fact hours(Employer: party, Worker: party, Week: date) = H: number
//! fact filing(Employer: party, Worker: party) = Status: one of (:single, :married, :head)
//! term rate(Shop: party, Courier: party) = Price: USD
//! fact paid(Payer: symbol "who paid it, such as acme") = Kind: one of (:wages "wages or salary", :tips)
//! ```
//!
//! A type is optional, and an argument without one may be anything. Types are checked when the
//! files are read, against every value written down (events, answers, expectations, and the
//! values written into rules), and when a rule gives a term its value. They are also what an
//! interface needs to build a form: the words in quotes after a choice say what it means, and the
//! words after an argument's type say what the argument is, to whoever is asked for it. Neither
//! changes what the type admits.

use crate::lang::{Cite, LangError, Tokens};
use crate::values::{show, Unit, Value};
use std::fmt;
use std::rc::Rc;

pub const KINDS: &[(&str, &str)] = &[
    ("party", "a party"),
    ("symbol", "a symbol"),
    ("date", "a date"),
    ("number", "a number"),
    ("text", "text in quotes"),
    ("yes_or_no", "yes or no"),
    ("amount", "an amount in some unit"),
    ("period", "a month, a quarter or a span of days, such as 2026-11, 2026-Q3 or 2025-07-01..2026-06-30"),
];

pub fn kind_described(kind: &str) -> Option<&'static str> {
    KINDS.iter().find(|(k, _)| *k == kind).map(|(_, d)| *d)
}

#[derive(Clone, Debug)]
pub struct Type {
    pub kind: Rc<str>,                 // one of KINDS, or "unit", or "one_of"
    pub units: Vec<(Unit, i32)>,       // for "unit"
    pub choices: Vec<Rc<str>>,         // for "one_of": the symbols allowed
    pub labels: Vec<String>,           // for "one_of": what each choice means, or ""
    pub cites: Vec<Vec<Cite>>,         // for "one_of": what each choice cites
    pub note: String,                  // what an argument of the type is, in words
}

/// Two types are the same if they admit the same values; the words aside.
impl PartialEq for Type {
    fn eq(&self, o: &Type) -> bool {
        self.kind == o.kind && self.units == o.units && self.choices == o.choices
    }
}

impl Type {
    pub fn of(kind: &str) -> Type {
        Type { kind: kind.into(), units: vec![], choices: vec![], labels: vec![], cites: vec![], note: String::new() }
    }

    pub fn party() -> Type {
        Type::of("party")
    }

    pub fn is(&self, kind: &str) -> bool {
        &*self.kind == kind
    }

    /// What a choice means, in words: as the type says, or its name, written as words.
    pub fn label(&self, choice: &str) -> String {
        if let Some(i) = self.choices.iter().position(|c| &**c == choice) {
            if !self.labels[i].is_empty() {
                return self.labels[i].clone();
            }
        }
        choice.replace('_', " ")
    }

    pub fn noted(&self, note: &str) -> Type {
        let mut t = self.clone();
        t.note = note.to_string();
        t
    }

    pub fn describe(&self) -> String {
        match &*self.kind {
            "unit" => format!("an amount in {}", self),
            "one_of" => format!("one of {}", self.choices.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", ")),
            k => kind_described(k).unwrap_or(k).to_string(),
        }
    }

    pub fn admits(&self, v: &Value) -> bool {
        match &*self.kind {
            "party" | "symbol" => matches!(v, Value::Sym(_)),
            "one_of" => matches!(v, Value::Sym(s) if self.choices.iter().any(|c| c == s)),
            "date" => matches!(v, Value::Date(_)),
            "period" => matches!(v, Value::Period(_) | Value::Span(..)),
            "number" => matches!(v, Value::Num(_)),
            "text" => matches!(v, Value::Text(_)),
            "yes_or_no" => matches!(v, Value::Bool(_)),
            "amount" => matches!(v, Value::Num(n) if n.is_zero()) || matches!(v, Value::Qty(q) if q.unit().is_some()),
            "unit" => matches!(v, Value::Num(n) if n.is_zero()) || matches!(v, Value::Qty(q) if *q.units == self.units),
            k => panic!("no kind {}", k),
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &*self.kind {
            "unit" => f.write_str(&self.units.iter().map(|(u, _)| u.name.to_string()).collect::<Vec<_>>().join("/")),
            "one_of" => write!(f, "one of ({})", self.choices.iter().map(|c| format!(":{}", c)).collect::<Vec<_>>().join(", ")),
            k => f.write_str(k),
        }
    }
}

/// After `Name:`, one of the kinds, a unit (USD, hour, USD/hour), or one of (:a, :b), each choice
/// with what it means in quotes after it, and any `cites` clauses, if the file says:
/// one of (:a "the first" cites 1(a) "words", :b).
pub fn parse_type(t: &mut Tokens, units: &indexmap::IndexMap<String, Unit>) -> Result<Type, LangError> {
    let (kind, text) = t.next();
    if kind != "name" {
        return Err(t.error(format!("expected a type, found {}", crate::text::repr(&text))));
    }
    if text == "one" {
        t.expect("of")?;
        t.expect("(")?;
        let mut choices: Vec<Rc<str>> = vec![];
        let mut labels = vec![];
        let mut cites = vec![];
        loop {
            let (kind, text) = t.next();
            if kind != "sym" {
                return Err(t.error(format!("a choice is a symbol, such as :single; found {}", crate::text::repr(&text))));
            }
            choices.push(text.as_str().into());
            labels.push(if t.peek().0 == "str" { crate::lang::unquoted(&t.next().1) } else { String::new() });
            let mut choice_cites = vec![];
            while t.peek().0 == "cite" {
                let place = t.here().clone();
                let (_, raw) = t.next();
                let c = crate::lang::parse_cite(&raw, "", usize::MAX, &place)?;
                if c.place.is_empty() && c.document.is_empty() {
                    return Err(LangError::at(&place, "a choice has no label to be a place: cites names the \
                        place its words are in, as cites 62(a) \"words\""));
                }
                choice_cites.push(c);
            }
            cites.push(choice_cites);
            if !t.accept(",") {
                break;
            }
        }
        t.expect(")")?;
        let mut seen = std::collections::HashSet::new();
        if !choices.iter().all(|c| seen.insert(c.clone())) {
            return Err(t.error("a choice is named twice"));
        }
        return Ok(Type { kind: "one_of".into(), units: vec![], choices, labels, cites, note: String::new() });
    }
    if kind_described(&text).is_some() {
        return Ok(Type::of(&text));
    }
    let Some(unit) = units.get(&text) else {
        let kinds: Vec<&str> = KINDS.iter().map(|(k, _)| *k).collect();
        return Err(t.error(format!("{} is not a type: {}, a unit, or one of (...)", text, kinds.join(", "))));
    };
    let mut powers = vec![(unit.clone(), 1)];
    while t.accept("/") {
        let (kind, below) = t.next();
        match units.get(&below) {
            Some(u) if kind == "name" => powers.push((u.clone(), -1)),
            _ => return Err(t.error(format!("{} is not a unit", crate::text::repr(&below)))),
        }
    }
    powers.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    Ok(Type { kind: "unit".into(), units: powers, choices: vec![], labels: vec![], cites: vec![], note: String::new() })
}

/// Why v cannot be the value of a declared argument, or None if it can.
pub fn mismatch(name: &str, typ: Option<&Type>, v: &Value) -> Option<String> {
    let typ = typ?;
    if typ.admits(v) {
        return None;
    }
    Some(format!("{} is {}, not {}", name, typ.describe(), show(v)))
}
