//! What can be done with a proof: show it, check it, and compare two of them.

use crate::engine::*;
use crate::lang::*;
use crate::values::{arith, call, compare, show, Tri, Value};
use crate::where_::Where;
use std::collections::HashSet;
use std::rc::Rc;

/// An instance, written out; a row of a table of ranges with the range it holds for.
pub fn shown_row(program: &Program, i: &Instance) -> String {
    let Some(ranges) = program.ranges.get(&i.pred) else { return i.to_string() };
    let Some(b) = i.rule.and_then(|r| ranges.rows.get(&r)) else { return i.to_string() };
    let args: Vec<String> = i.args.iter().enumerate()
        .map(|(k, a)| if k == ranges.col { ranges.written(b) } else { show(a) }).collect();
    let text = format!("{}({})", i.pred, args.join(", "));
    match &i.value {
        None | Some(Value::Bool(true)) => text,
        Some(Value::Unknown) => format!("{} = ?", text),
        Some(v) => format!("{} = {}", text, show(v)),
    }
}

pub fn describe_event(e: &Event) -> String {
    if e.attested.is_empty() {
        let because = e.because.clone().unwrap_or_default();
        return format!("assumed: its law is not encoded{}",
            if because.is_empty() { String::new() } else { format!(", because {}", because) });
    }
    let who: Vec<String> = e.attested.iter()
        .map(|(w, how)| if how.is_empty() { show(w) } else { format!("{} ({})", show(w), how) }).collect();
    format!("attested by {}, {}", who.join(", "), e.on.map(|d| d.to_string()).unwrap_or_else(|| "None".into()))
}

pub(crate) fn describe_denial(e: &Event) -> String {
    let args: Vec<_> = e.atom.args.iter().map(|a| a.lit_value().unwrap().clone()).collect();
    format!("not {}    [{}]", show_key(&e.atom.pred, &args, None), describe_event(e))
}

pub fn describe_answer(model: &Model, pred: &str, args: &[Value], answer: Option<usize>) -> String {
    let Some(a) = answer else {
        let (got, _) = model.answer_to(pred, args);
        return match got {
            Some(g) => format!("supposed {}", show(&g)),
            None => "OPEN".into(),
        };
    };
    let a = &model.program.answers[a];
    let mut text = format!("{}: judged by {} for {}, {}", show(&a.answer), show(&a.by), show(&a.for_), a.on);
    if let Some(cs) = model.contested.get(&(pred.into(), args.into())) {
        for &c in cs {
            let c = &model.program.challenges[c];
            text += &format!("; CHALLENGED by {}, {}", show(&c.by), c.on);
        }
    }
    text
}

// ---------------------------------------------------------------- showing

/// What a line of a proof names: a rule, or a contradiction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Named {
    Rule(usize),
    Contradiction(usize),
}

impl Named {
    pub fn cited<'a>(&self, program: &'a Program) -> &'a dyn Cited {
        match self {
            Named::Rule(r) => &program.rules[*r],
            Named::Contradiction(c) => &program.contradictions[*c],
        }
    }
}

/// What a proof is of: a conclusion, or a violation of a contradiction.
pub enum Of<'a> {
    Inst(InstId),
    Violation(&'a Violation),
}

struct Renderer<'m> {
    model: &'m mut Model,
    lines: Vec<(String, Option<Named>)>,
    seen: HashSet<InstId>,
}

impl Renderer<'_> {
    fn say(&mut self, text: String, rule: Option<Named>) {
        self.lines.push((text, rule));
    }

    fn node(&mut self, inst: InstId, depth: usize) {
        let pad = "  ".repeat(depth);
        let program = self.model.program.clone();
        let i = self.model.insts[inst].clone();
        let Some(rule) = i.rule else {
            let Some(event) = i.event.as_ref() else {
                // a table of ranges read for a period its rows do not settle
                let why = if i.reason.is_empty() { "which row is open".to_string() } else { i.reason.clone() };
                self.say(format!("{}{}    [{}]", pad, i, why), None);
                for p in &i.premises {
                    self.premise(p, depth + 1);
                }
                return;
            };
            self.say(format!("{}{}    [{}]", pad, i, describe_event(event)), None);
            return;
        };
        let r = &program.rules[rule];
        self.say(format!("{}{}    {}", pad, shown_row(&program, &i), r.label), Some(Named::Rule(rule)));
        if self.seen.contains(&inst) {
            self.lines.last_mut().unwrap().0 += "  (as above)";
            return;
        }
        self.seen.insert(inst);
        if !r.gloss.is_empty() {
            self.say(format!("{}    “{}”", pad, r.gloss), None);
        }
        for p in &i.premises {
            self.premise(p, depth + 1);
        }
        let cell = self.model.cell(&i.pred, &i.args).unwrap_or_default();
        for &other in &cell.instances {
            let o = self.model.insts[other].clone();
            let Some(orule) = o.rule else { continue };
            if other == inst {
                continue;
            }
            let or = &program.rules[orule];
            if or.targets.contains(&r.label) {
                self.exception(other, depth + 1);
            } else if o.defeated_by == Some(inst) {
                let under = match &o.value {
                    None => String::new(),
                    Some(v) if *v == Value::Bool(true) => String::new(),
                    Some(v) => format!(", under which {}", show(v)),
                };
                self.say(format!("{}  prevails over {}{}", pad, or.label, under), Some(Named::Rule(orule)));
            }
        }
    }

    fn exception(&mut self, other: InstId, depth: usize) {
        let pad = "  ".repeat(depth);
        let program = self.model.program.clone();
        let o = self.model.insts[other].clone();
        let orule = o.rule.unwrap();
        let label = &program.rules[orule].label;
        if o.final_ == Some(OUT) {
            if o.reason == "not in force on that date" {
                return;
            }
            self.say(format!("{}except under {}?  no: {}", pad, label, o.reason), Some(Named::Rule(orule)));
            for p in &o.premises {
                if let Ground::Decision { .. } = p {
                    self.premise(p, depth + 1);
                }
            }
        } else if let Some(by) = o.defeated_by {
            let b = self.model.insts[by].clone();
            let brule = b.rule.unwrap();
            let br = &program.rules[brule];
            self.say(format!("{}except under {}?  no: that is set aside by {}", pad, label, br.label),
                Some(Named::Rule(brule)));
            if !br.gloss.is_empty() {
                self.say(format!("{}    “{}”", pad, br.gloss), None);
            }
            for p in &b.premises {
                self.premise(p, depth + 1);
            }
        } else {
            self.say(format!("{}except under {}?  OPEN", pad, label), Some(Named::Rule(orule)));
            for p in &o.premises {
                if let Ground::Decision { .. } = p {
                    self.premise(p, depth + 1);
                }
            }
        }
    }

    fn premise(&mut self, p: &Ground, depth: usize) {
        let pad = "  ".repeat(depth);
        match p {
            Ground::Read(i) => self.node(*i, depth),
            Ground::Scoped { context, premises } => {
                let changes = &context.changes;
                let mut words = vec![];
                for label in &changes.without.rules {
                    words.push(format!("without \"{}\"", label));
                }
                for pred in &changes.without.predicates {
                    words.push(format!("without {}", pred));
                }
                for ((p, args), value) in &changes.assuming {
                    words.push(format!("assuming {}", show_key(p, args, Some(value))));
                }
                self.say(format!("{}{}", pad, words.join(" ")), None);
                let model = self.model.children.get_mut(context).unwrap();
                let mut inner = Renderer { model, lines: vec![], seen: HashSet::new() };
                for p in premises {
                    inner.premise(p, depth + 1);
                }
                self.lines.extend(inner.lines);
            }
            Ground::Decision { pred, args, answer, .. } => {
                let text = format!("{}{}?  {}", pad, show_key(pred, args, None), describe_answer(self.model, pred, args, *answer));
                self.say(text, None);
            }
            Ground::Absent { pred, pattern, where_, basis } => {
                if let Absence::Denied(id) = basis {
                    self.say(format!("{}{}", pad, describe_denial(&self.model.program.denials[*id])), None);
                    return;
                }
                if let Absence::Stated(id) = basis {
                    self.node(*id, depth);
                    return;
                }
                let why = match basis {
                    Absence::Open => "    [not stated: undecided]".into(),
                    Absence::Closed => "    [otherwise absent]".into(),
                    Absence::Default(v) => format!("    [nothing stated: the value otherwise is {}]", show(v)),
                    _ => String::new(),
                };
                let args: Vec<String> = pattern.iter().map(|a| a.as_ref().map(show).unwrap_or_else(|| "_".into())).collect();
                self.say(format!("{}no {}({}){}{why}", pad, pred, args.join(", "),
                    if where_.is_empty() { String::new() } else { format!(" where {}", where_) }), None);
            }
            Ground::Test(text) => self.say(format!("{}{}", pad, text), None),
            Ground::Unstated { pred, args } => {
                self.say(format!("{}{}    [not stated: undecided]", pad, show_key(pred, args, None)), None)
            }
            Ground::Missing { pred, args } => {
                self.say(format!("{}no row for {}: not encoded", pad, show_key(pred, args, None)), None)
            }
            Ground::Otherwise { pred, args, value } => {
                let nothing = if self.model.program.facts.contains_key(pred) { "stated" } else { "concluded" };
                self.say(format!("{}{}    [nothing {}: the value otherwise]", pad, show_key(pred, args, Some(value)),
                    nothing), None)
            }
            Ground::Total { pred, insts, kind, parts, completion, .. } => {
                if let Some(id) = completion {
                    self.say(format!("{}{}", pad, describe_denial(&self.model.program.denials[*id])), None);
                }
                if insts.is_empty() {
                    let what = if *kind == "sum" { "add up".to_string() } else { format!("take the {} of", kind) };
                    self.say(format!("{}no {} to {}", pad, pred, what), None);
                }
                for i in insts {
                    self.node(*i, depth);
                }
                for part in parts {
                    self.say(format!("{}{}", pad, part), None);
                }
            }
        }
    }
}

/// The proof, a line for each step, each with the rule it names, if it names one, so that a view
/// can link it to the text it encodes. Of a violation: the contradiction, and the proof of each
/// premise it found so.
pub fn render_with_rules(model: &mut Model, of: Of) -> Vec<(String, Option<Named>)> {
    let mut r = Renderer { model, lines: vec![], seen: HashSet::new() };
    match of {
        Of::Violation(v) => {
            let program = r.model.program.clone();
            let c = &program.contradictions[v.contradiction];
            r.say(format!("contradiction {}{}", c.label, if v.certain() { "" } else { ", if what is open goes so" }),
                Some(Named::Contradiction(v.contradiction)));
            if !c.gloss.is_empty() {
                r.say(format!("    “{}”", c.gloss), None);
            }
            for p in &v.premises {
                r.premise(p, 1);
            }
        }
        Of::Inst(i) => r.node(i, 0),
    }
    r.lines
}

pub fn render(model: &mut Model, of: Of) -> Vec<String> {
    render_with_rules(model, of).into_iter().map(|(l, _)| l).collect()
}

/// A judgment a conclusion rests on: (judgment, arguments, the recorded answer).
#[derive(Clone, Debug)]
pub struct Decided {
    pub pred: Rc<str>,
    pub args: Args,
    pub wanted: bool,
    pub answer: Option<usize>,
}

/// Every human judgment a conclusion rests on, including those that ruled an exception out.
pub fn decisions_in(model: &mut Model, inst: InstId) -> Vec<Decided> {
    let mut out: Vec<Decided> = vec![];
    let mut seen = HashSet::new();
    fn visit(model: &mut Model, inst: InstId, out: &mut Vec<Decided>, seen: &mut HashSet<InstId>) {
        if !seen.insert(inst) {
            return;
        }
        let i = model.insts[inst].clone();
        for p in &i.premises {
            match p {
                Ground::Decision { pred, args, wanted, answer } => {
                    if !model.bindings.contains_key(&(pred.clone(), args.clone()))
                        && !out.iter().any(|d| d.pred == *pred && d.args == *args) {
                        out.push(Decided { pred: pred.clone(), args: args.clone(), wanted: *wanted, answer: *answer });
                    }
                }
                Ground::Scoped { context, premises } => {
                    let child = model.children.get_mut(context).unwrap();
                    let mut local = HashSet::new();
                    for j in reads(premises) {
                        visit(child, j, out, &mut local);
                    }
                }
                Ground::Read(j) => visit(model, *j, out, seen),
                Ground::Total { insts, .. } => {
                    for j in insts {
                        visit(model, *j, out, seen);
                    }
                }
                _ => {}
            }
        }
        let Some(rule) = i.rule else { return };
        let label = model.program.rules[rule].label.clone();
        let cell = model.cell(&i.pred, &i.args);
        for other in cell.map(|c| c.instances).unwrap_or_default() {
            // An exception set aside by another rule does not matter, whatever was judged.
            let o = &model.insts[other];
            if let Some(orule) = o.rule {
                if model.program.rules[orule].targets.contains(&label) && o.defeated_by.is_none() {
                    visit(model, other, out, seen);
                }
            }
        }
    }
    visit(model, inst, &mut out, &mut seen);
    out
}

pub fn facts_in(model: &Model, inst: InstId) -> Vec<InstId> {
    evidence_in(model, inst).facts
}

#[derive(Default)]
pub(crate) struct AuditEvidence {
    pub facts: Vec<InstId>,
    pub absences: std::collections::BTreeSet<String>,
}

pub(crate) fn evidence_in(model: &Model, inst: InstId) -> AuditEvidence {
    let mut out = AuditEvidence::default();
    let mut seen = HashSet::new();
    fn visit(root: &Model, model: &Model, inst: InstId, out: &mut AuditEvidence, seen: &mut HashSet<InstId>) {
        if !seen.insert(inst) {
            return;
        }
        let i = model.inst(inst);
        if i.event.is_some() {
            // Instance numbers are local. Report the actual ledger entry in the caller's
            // numbering, even when it was read only inside two or more nested scopes.
            if std::ptr::eq(root, model) {
                if !out.facts.contains(&inst) {
                    out.facts.push(inst);
                }
            } else if let Some(cell) = root.cells(&i.pred).and_then(|t| t.get(&i.args)) {
                for &id in &cell.instances {
                    if root.inst(id).value == i.value && !out.facts.contains(&id) {
                        out.facts.push(id);
                    }
                }
            }
        }
        grounds(root, model, &i.premises, out, seen);
    }
    fn grounds(root: &Model, model: &Model, premises: &[Ground], out: &mut AuditEvidence, seen: &mut HashSet<InstId>) {
        for p in premises {
            match p {
                Ground::Scoped { context, premises } => {
                    grounds(root, &model.children[context], premises, out, &mut HashSet::new());
                }
                Ground::Otherwise { pred, args, value } => {
                    out.absences.insert(format!("{}    [otherwise]", show_key(pred, args, Some(value))));
                }
                Ground::Absent { basis: Absence::Denied(id), .. }
                | Ground::Total { completion: Some(id), .. } => {
                    out.absences.insert(describe_denial(&model.program.denials[*id]));
                }
                Ground::Absent { pred, pattern, basis: basis @ (Absence::Default(_) | Absence::Closed), .. } => {
                    let args: Vec<_> = pattern.iter().map(|v| v.clone().unwrap_or(Value::Any)).collect();
                    let value = if let Absence::Default(v) = basis { show(v) } else { "absent".into() };
                    out.absences.insert(format!("{}    [otherwise {}]", show_key(pred, &args, None), value));
                }
                _ => {}
            }
        }
        for j in reads(premises) {
            visit(root, model, j, out, seen);
        }
    }
    visit(model, model, inst, &mut out, &mut seen);
    out
}

// ---------------------------------------------------------------- checking

#[derive(Clone, Debug, PartialEq)]
pub struct BadProof(pub String);

impl std::fmt::Display for BadProof {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

enum VErr {
    Bad(String),
    /// A term read in a condition has no value there, so that comparison does not hold.
    NoValue,
    Eval(EvalErr),
}

impl From<EvalErr> for VErr {
    fn from(e: EvalErr) -> VErr {
        VErr::Eval(e)
    }
}

impl From<crate::values::ValueProblem> for VErr {
    fn from(e: crate::values::ValueProblem) -> VErr {
        VErr::Eval(EvalErr::Problem(e.0))
    }
}

type VResult<T> = Result<T, VErr>;

struct Verifier<'m> {
    program: Rc<Program>, // the text being audited, shared by all scopes
    model: &'m mut Model,
    done: HashSet<InstId>,
    ledger: &'m Ledger,
}

/// The events and assumptions of a program, each as (predicate, arguments, value).
struct Ledger(HashSet<(Rc<str>, Vec<Value>, Value)>);

impl Ledger {
    fn of(program: &Program) -> Ledger {
        Ledger(program.events.iter().chain(&program.assumptions).map(|e| {
            (e.atom.pred.clone(), e.atom.args.iter().map(|a| a.lit_value().unwrap().clone()).collect(),
             e.atom.value.lit_value().cloned().unwrap_or(Value::Bool(true)))
        }).collect())
    }
}

/// One step of a proof being checked: the rule's body read against what the instance recorded.
struct Checking {
    label: Rc<str>,
    shown: String,
    env: Env,
    premises: std::collections::VecDeque<Ground>,
    bound: std::collections::BTreeSet<Rc<str>>,
}

fn ground_name(g: &Ground) -> &'static str {
    match g {
        Ground::Read(_) => "Read",
        Ground::Scoped { .. } => "Scoped",
        Ground::Absent { .. } => "Absent",
        Ground::Decision { .. } => "Decision",
        Ground::Test(_) => "Test",
        Ground::Unstated { .. } => "Unstated",
        Ground::Missing { .. } => "Missing",
        Ground::Otherwise { .. } => "Otherwise",
        Ground::Total { .. } => "Total",
    }
}

fn is_true(t: Result<Tri, crate::values::ValueProblem>) -> VResult<bool> {
    Ok(t? == Tri::True)
}

fn describe_expr(e: &Expr) -> String {
    match e {
        Expr::Wild => "Wild()".into(),
        Expr::Unencoded => "Unencoded()".into(),
        other => format!("{:?}", other),
    }
}

impl Verifier<'_> {
    fn take(&mut self, c: &mut Checking, kind: &str) -> VResult<Ground> {
        match c.premises.front() {
            Some(g) if ground_name(g) == kind => Ok(c.premises.pop_front().unwrap()),
            _ => Err(VErr::Bad(format!("{}: {} needs a {} here", c.shown, c.label, kind))),
        }
    }

    /// What an expression comes to, each term it reads taken from the premises in turn; or,
    /// where nothing was recorded (in an aggregate's or a negation's conditions), from the model
    /// directly.
    fn value_of(&mut self, c: &mut Checking, e: &Expr, direct: bool) -> VResult<Value> {
        match e {
            Expr::Lit(v) => Ok(v.clone()),
            Expr::Implicit => Ok(Value::Bool(true)),
            Expr::Var(n) => c.env.get(n).cloned().ok_or_else(|| VErr::Eval(EvalErr::Key(n.to_string()))),
            Expr::Bin(op, l, r) => {
                let left = self.value_of(c, l, direct)?;
                let right = self.value_of(c, r, direct)?;
                Ok(arith(op, &left, &right)?)
            }
            Expr::Call(f, args) => {
                let mut values = vec![];
                for a in args {
                    values.push(self.value_of(c, a, direct)?);
                }
                Ok(call(f, &values)?)
            }
            Expr::Lookup(pred, args) => {
                let mut values = vec![];
                for a in args {
                    values.push(self.value_of(c, a, direct)?);
                }
                if direct {
                    let atom = Atom { pred: pred.clone(), args: values.iter().cloned().map(Expr::Lit).collect(), value: Expr::Wild };
                    let hits = self.model.lookup(&atom, &Env::default())?;
                    let found = hits.iter().find(|(i, _)| self.model.insts[*i].final_ == Some(IN));
                    return match found {
                        Some((i, _)) => Ok(self.model.insts[*i].value.clone().unwrap()),
                        None if hits.is_empty() => self.model.otherwise_of(pred, &values)?.ok_or(VErr::NoValue),
                        None => Err(VErr::NoValue),
                    };
                }
                if let Some(Ground::Otherwise { pred: p, args: a, .. }) = c.premises.front() {
                    if p == pred && **a == *values {
                        let Ground::Otherwise { value, .. } = self.take(c, "Otherwise")? else { unreachable!() };
                        self.by_default(c, pred, &values, &value)?;
                        return Ok(value);
                    }
                }
                let fits = match c.premises.front() {
                    Some(Ground::Read(i)) if self.program.ranges.contains_key(pred) => {
                        let i = *i;
                        self.model.insts[i].pred == *pred && self.range_read(pred, i, &values)?
                    }
                    Some(Ground::Read(i)) => {
                        let got = &self.model.insts[*i];
                        got.pred == *pred && got.args.len() == values.len() && got.args.iter().zip(&values)
                            .all(|(v, a)| v.is_any() || compare("=", v, a).map(|t| t == Tri::True).unwrap_or(false))
                    }
                    _ => false,
                };
                if !fits {
                    return Err(VErr::NoValue);
                }
                let Ground::Read(got) = self.take(c, "Read")? else { unreachable!() };
                self.step(got)?;
                Ok(self.model.insts[got].value.clone().unwrap())
            }
            Expr::Sum(s) => {
                let at = match &s.at {
                    Some(x) => Some(self.value_of(c, x, direct)?),
                    None => None,
                };
                let Ground::Total { insts, completion, .. } = self.take(c, "Total")? else { unreachable!() };
                let known = Env(c.env.0.iter().filter(|(n, _)| c.bound.contains(n)).cloned().collect());
                if completion != self.model.completion(&s.atom, &known)? {
                    return Err(VErr::Bad(format!("{}: wrong attestation for {}", c.shown, s.atom.pred)));
                }
                let mut keys = vec![];
                let mut patterns = s.atom.args.clone();
                patterns.push(s.atom.value.clone());
                for &i in &insts {
                    let got = self.model.insts[i].clone();
                    let mut values: Vec<Value> = got.args.to_vec();
                    values.push(got.value.clone().unwrap());
                    if got.pred != s.atom.pred || !self.agrees(c, &patterns, &values, true)? {
                        return Err(VErr::Bad(format!("{}: {} does not belong in the {}", c.shown, got, s.kind)));
                    }
                    self.step(i)?;
                    if s.by.is_some() {
                        let saved = own_values(c, &s.atom.args, &got.args);
                        let k = self.value_of(c, s.by.as_ref().unwrap(), true);
                        restore(c, saved);
                        keys.push(k?);
                    }
                }
                let unique: HashSet<&InstId> = insts.iter().collect();
                if unique.len() != insts.len() {
                    return Err(VErr::Bad(format!("{}: something is counted twice", c.shown)));
                }
                let values: Vec<Value> = insts.iter().map(|i| self.model.insts[*i].value.clone().unwrap()).collect();
                if let Some(at) = at {
                    return Ok(marginal(&values, &keys, &at)?.0);
                }
                Ok(aggregate(s.kind, &values, &keys, "")?)
            }
            Expr::AggList(kind, items) => {
                let mut values = vec![];
                for item in items {
                    let saved = c.premises.clone();
                    match self.value_of(c, item, direct) {
                        Ok(v) => values.push(v),
                        Err(VErr::NoValue) => {
                            c.premises = saved;
                            if !direct && self.value_of(c, item, true).is_ok() {
                                return Err(VErr::Bad(format!("{}: omitted an existing value from {} of (...)",
                                    c.shown, kind)));
                            }
                        }
                        Err(e) => return Err(e),
                    }
                }
                Ok(aggregate(kind, &values, &[], "")?)
            }
            other => Err(VErr::Bad(format!("{}: cannot evaluate {}", c.shown, describe_expr(other)))),
        }
    }

    fn agrees(&mut self, c: &mut Checking, patterns: &[Expr], values: &[Value], local: bool) -> VResult<bool> {
        if patterns.len() != values.len() {
            return Err(VErr::Eval(EvalErr::Problem(format!("zip() argument 2 is {} than argument 1",
                if values.len() < patterns.len() { "shorter" } else { "longer" }))));
        }
        for (p, v) in patterns.iter().zip(values) {
            if p.is_wild() || v.is_any() || (local && matches!(p, Expr::Var(n) if !c.bound.contains(n))) {
                continue;
            }
            let wanted = self.value_of(c, p, false)?;
            if !is_true(compare("=", &wanted, v))? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether a condition holds: True, False, or Unknown, as the engine decides it.
    fn holds(&mut self, c: &mut Checking, cond: &Expr, direct: bool) -> VResult<Tri> {
        match cond {
            Expr::Either(options) => {
                let mut verdicts = vec![];
                for o in options {
                    verdicts.push(self.holds(c, o, direct)?);
                }
                Ok(if verdicts.contains(&Tri::True) { Tri::True }
                   else if verdicts.contains(&Tri::Unknown) { Tri::Unknown } else { Tri::False })
            }
            Expr::Both(parts) => {
                let mut verdicts = vec![];
                for p in parts {
                    verdicts.push(self.holds(c, p, direct)?);
                }
                Ok(if verdicts.contains(&Tri::False) { Tri::False }
                   else if verdicts.contains(&Tri::Unknown) { Tri::Unknown } else { Tri::True })
            }
            Expr::Cmp(op, left, right) => {
                let r = match self.value_of(c, right, direct) {
                    Err(VErr::NoValue) => return Ok(Tri::False),
                    other => other?,
                };
                let l = match self.value_of(c, left, direct) {
                    Err(VErr::NoValue) => return Ok(Tri::False),
                    other => other?,
                };
                Ok(compare(op, &l, &r)?)
            }
            other => Err(VErr::Bad(format!("{}: cannot evaluate {}", c.shown, describe_expr(other)))),
        }
    }

    /// Whether conditions on a negation hold, its own variables taking these values.
    fn meets(&mut self, c: &mut Checking, where_: &[Expr], patterns: &[Expr], values: &[Value]) -> VResult<bool> {
        let saved = own_values(c, patterns, values);
        let mut result = Ok(true);
        for cond in where_ {
            match self.holds(c, cond, true) {
                Ok(Tri::False) => {
                    result = Ok(false);
                    break;
                }
                Ok(_) => {}
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        restore(c, saved);
        result
    }

    /// Whether a row of a table of ranges is one that reading it for these values finds.
    fn range_read(&mut self, pred: &Rc<str>, row: InstId, values: &[Value]) -> VResult<bool> {
        let atom = Atom { pred: pred.clone(), args: values.iter().cloned().map(Expr::Lit).collect(), value: Expr::Wild };
        Ok(self.model.lookup(&atom, &Env::default())?.iter().any(|(i, _)| *i == row))
    }

    /// That nothing holds for the key, and the value is what its declaration takes otherwise.
    fn by_default(&mut self, c: &Checking, pred: &Rc<str>, args: &[Value], value: &Value) -> VResult<()> {
        if self.model.holds_any(pred, args)? {
            return Err(VErr::Bad(format!("{}: {} has a value, not the one it takes otherwise", c.shown,
                show_key(pred, args, None))));
        }
        match self.model.otherwise_of(pred, args)? {
            Some(v) if is_true(compare("=", &v, value))? => Ok(()),
            _ => Err(VErr::Bad(format!("{}: {} is not what {} takes otherwise", c.shown, show(value),
                show_key(pred, args, None)))),
        }
    }

    fn resolve_atom_exprs(&mut self, c: &mut Checking, atom: &Atom) -> VResult<Atom> {
        let needs = |e: &Expr| inside(e).into_iter().any(|y| matches!(y, Expr::Lookup(..) | Expr::Sum(_) | Expr::AggList(..)));
        if !atom.args.iter().chain([&atom.value]).any(needs) {
            return Ok(atom.clone());
        }
        let mut args = Vec::with_capacity(atom.args.len());
        for a in &atom.args {
            args.push(if needs(a) { Expr::Lit(self.value_of(c, a, false)?) } else { a.clone() });
        }
        let value = if needs(&atom.value) { Expr::Lit(self.value_of(c, &atom.value, false)?) } else { atom.value.clone() };
        Ok(Atom { pred: atom.pred.clone(), args, value })
    }

    fn read_atom(&mut self, c: &mut Checking, resolved: &Atom) -> VResult<()> {
        let program = self.program.clone();
        let shown = c.shown.clone();
        if matches!(c.premises.front(), Some(Ground::Otherwise { .. })) {
            let Ground::Otherwise { pred, args, value } = self.take(c, "Otherwise")? else { unreachable!() };
            let mut patterns = resolved.args.clone();
            patterns.push(resolved.value.clone());
            let mut values: Vec<Value> = args.to_vec();
            values.push(value.clone());
            if pred != resolved.pred || !self.agrees(c, &patterns, &values, false)? {
                return Err(VErr::Bad(format!("{}: {} is not what {} asks for", shown,
                    show_key(&pred, &args, Some(&value)), c.label)));
            }
            c.bound.extend(atom_variables(resolved));
            self.by_default(c, &pred, &args, &value)?;
        } else {
            let Ground::Read(got) = self.take(c, "Read")? else { unreachable!() };
            let g = self.model.insts.get(got).cloned()
                .ok_or_else(|| VErr::Bad(format!("{}: missing premise", shown)))?;
            let mut patterns = resolved.args.clone();
            patterns.push(resolved.value.clone());
            let mut values: Vec<Value> = g.args.to_vec();
            values.push(g.value.clone().ok_or(VErr::NoValue)?);
            if let Some(col) = program.ranges.get(&resolved.pred).map(|r| r.col) {
                let p = &resolved.args[col];
                if !p.is_wild() && !matches!(p, Expr::Var(n) if !c.bound.contains(n)) {
                    // the row is one whose range holds what it is read for
                    let mut read = vec![];
                    for (i, (q, a)) in resolved.args.iter().zip(g.args.iter()).enumerate() {
                        let open = q.is_wild() || matches!(q, Expr::Var(n) if !c.bound.contains(n));
                        read.push(if i == col || (a.is_any() && !open) { Some(self.value_of(c, q, false)?) }
                                  else { Some(a.clone()) });
                    }
                    let read: Vec<Value> = read.into_iter().map(|x| x.unwrap()).collect();
                    if !self.range_read(&resolved.pred, got, &read)? {
                        return Err(VErr::Bad(format!("{}: {} is not the row for {}", shown, g,
                            show_key(&resolved.pred, &read, None))));
                    }
                    values[col] = read[col].clone();
                }
            }
            if g.pred != resolved.pred || !self.agrees(c, &patterns, &values, false)? {
                return Err(VErr::Bad(format!("{}: {} is not what {} asks for", shown, g, c.label)));
            }
            c.bound.extend(atom_variables(resolved));
            self.step(got)?;
        }
        Ok(())
    }

    fn step(&mut self, inst: InstId) -> VResult<()> {
        if !self.done.insert(inst) {
            return Ok(());
        }
        let i = self.model.insts[inst].clone();
        let shown = i.to_string();
        if let Some(value) = self.model.bindings.get(&(i.pred.clone(), i.args.clone())) {
            if i.rule.is_none() && i.event.is_none() && i.premises.is_empty()
                && i.final_ == Some(IN) && i.value.as_ref() == Some(value) {
                return Ok(());
            }
            return Err(VErr::Bad(format!("{}: does not match the scoped assumption", shown)));
        }
        if self.model.without.predicates.contains(&i.pred) && i.event.is_some()
            || i.rule.is_some_and(|r| self.model.without.excludes(&self.program.rules[r])) {
            return Err(VErr::Bad(format!("{}: suspended in this scope", shown)));
        }
        if i.final_ != Some(IN) {
            return Err(VErr::Bad(format!("{} is not established", shown)));
        }
        let Some(rule) = i.rule else {
            let value = i.value.clone().unwrap();
            if i.event.is_none() && i.premises.is_empty() && i.reason.ends_with(": the value otherwise") {
                if self.model.holds_any(&i.pred, &i.args)? {
                    return Err(VErr::Bad(format!("{}: {} has a value, not the one it takes otherwise",
                        shown, show_key(&i.pred, &i.args, None))));
                }
                match self.model.otherwise_of(&i.pred, &i.args)? {
                    Some(v) if is_true(compare("=", &v, &value))? => return Ok(()),
                    _ => return Err(VErr::Bad(format!("{}: {} is not what {} takes otherwise", shown,
                        show(&value), show_key(&i.pred, &i.args, None)))),
                }
            }
            if i.event.is_none() && i.premises.len() == 1 {
                if let Ground::Read(d) = i.premises[0] {
                    self.step(d)?;
                    let di = self.model.insts[d].clone();
                    let disapplies = di.rule.map(|r| self.program.rules[r].head.is_none()).unwrap_or(false);
                    if !disapplies || di.pred != i.pred || di.args != i.args {
                        return Err(VErr::Bad(format!("{}: not set aside by {}", shown, di)));
                    }
                    let cell = self.model.cell(&i.pred, &i.args).unwrap_or_default();
                    for other in cell.instances {
                        let o = &self.model.insts[other];
                        if o.rule.map(|r| self.program.rules[r].head.is_some()).unwrap_or(false)
                            && o.final_ == Some(IN) {
                            return Err(VErr::Bad(format!("{}: {} still stands", shown, o)));
                        }
                    }
                    match self.model.otherwise_of(&i.pred, &i.args)? {
                        Some(v) if is_true(compare("=", &v, &value))? => return Ok(()),
                        _ => return Err(VErr::Bad(format!("{}: {} is not what {} takes otherwise", shown,
                            show(&value), show_key(&i.pred, &i.args, None)))),
                    }
                }
            }
            if !self.ledger.0.contains(&(i.pred.clone(), i.args.to_vec(), value)) {
                return Err(VErr::Bad(format!("{}: no such event or assumption in the ledger", shown)));
            }
            return Ok(());
        };
        let program = self.program.clone();
        let r = &program.rules[rule];
        let mut bound = std::collections::BTreeSet::new(); // what the body has given a value to so far
        if i.given || program.demand.contains(&r.key.pred) {
            bound = args_variables(&r.key.args);
        }
        let mut c = Checking {
            label: r.label.clone(), shown: shown.clone(), env: i.env.clone(),
            premises: i.premises.iter().cloned().collect(), bound,
        };
        for lit in &r.body {
            match lit {
                Premise::Atom(atom) => {
                    let resolved = self.resolve_atom_exprs(&mut c, atom)?;
                    self.read_atom(&mut c, &resolved)?;
                }
                Premise::Scoped(atom, scope) => {
                    // Recompute the changes from the rule in the *outer* environment. Only
                    // the read and its entire subproof use the corresponding inner tables.
                    let expected = Context::resolve(&atom.pred, scope, |e| self.value_of(&mut c, e, false))?;
                    let resolved = self.resolve_atom_exprs(&mut c, atom)?;
                    let Ground::Scoped { context, premises } = self.take(&mut c, "Scoped")? else { unreachable!() };
                    if *context != expected {
                        return Err(VErr::Bad(format!("{}: wrong scope for {}", shown, atom.pred)));
                    }
                    let model = self.model.children.get_mut(&expected)
                        .ok_or_else(|| VErr::Bad(format!("{}: missing scoped model", shown)))?;
                    let mut inner = Verifier { program: program.clone(), model, ledger: self.ledger, done: HashSet::new() };
                    let rest = std::mem::replace(&mut c.premises, premises.into());
                    inner.read_atom(&mut c, &resolved)?;
                    if !c.premises.is_empty() {
                        return Err(VErr::Bad(format!("{}: extra premises in scope", shown)));
                    }
                    c.premises = rest;
                }
                Premise::Not(atom, where_) => {
                    let resolved = self.resolve_atom_exprs(&mut c, atom)?;
                    let Ground::Absent { pred, pattern, where_: text, basis } = self.take(&mut c, "Absent")?
                        else { unreachable!() };
                    let mut patterns = resolved.args.clone();
                    patterns.push(resolved.value.clone());
                    let known = Env(c.env.0.iter().filter(|(n, _)| c.bound.contains(n)).cloned().collect());
                    let expected = self.model.pattern(&resolved, &known)?;
                    let conditions = where_.iter().map(|w| show_expr(w, &known.lookup())).collect::<Vec<_>>().join(" and ");
                    if pred != resolved.pred || pattern != expected || text != conditions || basis == Absence::Open
                        || basis != self.model.absence(&pred, &pattern)? {
                        return Err(VErr::Bad(format!("{}: absence of {} is not established", shown, resolved.pred)));
                    }
                    if let Absence::Stated(id) = basis {
                        self.step(id)?;
                    }
                    for (args, holding) in self.model.candidates(&resolved.pred, &resolved.args, &known) {
                        for h in holding {
                            let mut values: Vec<Value> = args.to_vec();
                            values.push(self.model.insts[h].value.clone().unwrap());
                            if self.agrees(&mut c, &patterns, &values, true)?
                                && self.meets(&mut c, where_, &patterns, &values)? {
                                return Err(VErr::Bad(format!("{}: {} needs there to be no {}", shown, r.label,
                                    show_key(&resolved.pred, &args, None))));
                            }
                        }
                    }
                    if !resolved.value.is_wild() {
                        if let Some(def) = self.model.by_default(&resolved, &Step::new(known))? {
                            if let Some(Ground::Otherwise { pred, args, value }) = def.premises.last() {
                                let mut values: Vec<Value> = args.to_vec();
                                values.push(value.clone());
                                if self.meets(&mut c, where_, &patterns, &values)? {
                                    return Err(VErr::Bad(format!("{}: {} needs there to be no {} (otherwise {})",
                                        shown, r.label, show_key(pred, args, None), show(value))));
                                }
                            }
                        }
                    }
                }
                Premise::Cond(cond @ (Expr::Either(_) | Expr::Both(_))) => {
                    if let Some((n, choices)) = one_of_binding(cond) {
                        if !c.bound.contains(n) {
                            let Some(lv) = c.env.get(n).cloned() else {
                                return Err(VErr::Bad(format!("{}: {} has no value", shown, n)));
                            };
                            c.bound.insert(n.clone());
                            let mut matched = false;
                            for rhs in &choices {
                                let saved = c.premises.clone();
                                match self.value_of(&mut c, rhs, false) {
                                    Ok(rv) if is_true(compare("=", &lv, &rv))? => {
                                        matched = true;
                                        break;
                                    }
                                    _ => c.premises = saved,
                                }
                            }
                            if !matched {
                                return Err(VErr::Bad(format!("{}: {} does not hold", shown, show_expr(cond, &c.env.lookup()))));
                            }
                            continue;
                        }
                    }
                    let verdict = self.holds(&mut c, cond, false)?;
                    self.take(&mut c, "Test")?;
                    if verdict != Tri::True {
                        return Err(VErr::Bad(format!("{}: {} does not hold", shown, show_expr(cond, &c.env.lookup()))));
                    }
                }
                Premise::Judged(atom, wanted) => {
                    let resolved = self.resolve_atom_exprs(&mut c, atom)?;
                    let Ground::Decision { pred, args: dargs, answer, .. } = self.take(&mut c, "Decision")? else { unreachable!() };
                    let mut args = vec![];
                    for a in &resolved.args {
                        args.push(self.value_of(&mut c, a, false)?);
                    }
                    let (got, recorded) = self.model.answer_to(&pred, &dargs);
                    let so = if !matches!(resolved.value, Expr::Implicit) {
                        // answered with a value
                        if let Expr::Var(n) = &resolved.value {
                            c.bound.insert(n.clone());
                        }
                        match &got {
                            None => false,
                            Some(g) => {
                                let v = self.value_of(&mut c, &resolved.value, false)?;
                                is_true(compare("=", &v, g))?
                            }
                        }
                    } else {
                        got == Some(Value::Bool(*wanted))
                    };
                    if pred != resolved.pred || *dargs != *args || answer != recorded || !so {
                        return Err(VErr::Bad(format!("{}: {} was not so judged", shown, show_key(&resolved.pred, &args, None))));
                    }
                }
                Premise::Cond(Expr::Cmp(op, left, right)) => {
                    let rv = self.value_of(&mut c, right, false)?;
                    let lv = self.value_of(&mut c, left, false)?;
                    match &**left {
                        Expr::Var(n) if *op == "=" && !c.bound.contains(n) => {
                            c.bound.insert(n.clone());
                        }
                        _ => {
                            self.take(&mut c, "Test")?;
                        }
                    }
                    if !is_true(compare(op, &lv, &rv))? {
                        return Err(VErr::Bad(format!("{}: {} {} {} is false", shown, show(&lv), op, show(&rv))));
                    }
                }
                Premise::Cond(other) => {
                    return Err(VErr::Bad(format!("{}: cannot evaluate {}", shown, describe_expr(other))));
                }
            }
        }
        if !r.periods.is_empty() {
            let at = self.value_of(&mut c, r.at.as_ref().unwrap(), false)?;
            let mut any = false;
            for (s, u) in &r.periods {
                let after = match s {
                    None => true,
                    Some(s) => is_true(compare("<=", &Value::Date(*s), &at))?,
                };
                let before = match u {
                    None => true,
                    Some(u) => is_true(compare("<=", &at, &Value::Date(*u)))?,
                };
                if after && before {
                    any = true;
                    break;
                }
            }
            if !any {
                return Err(VErr::Bad(format!("{}: {} was not in force on {}", shown, r.label, at)));
            }
        }
        let follows = match &r.head {
            Some(head) => self.agrees(&mut c, &head.args, &i.args, false)? && {
                let v = self.value_of(&mut c, &head.value, false)?;
                is_true(compare("=", &v, i.value.as_ref().unwrap()))?
            },
            None => i.value.is_none() && self.agrees(&mut c, &r.key.args, &i.args, true)?,
        };
        if !follows {
            return Err(VErr::Bad(format!("{} does not follow from {}", shown, r.label)));
        }
        if let Some(due) = &r.due {
            let v = self.value_of(&mut c, due, false)?;
            let ok = match &i.due {
                Some(d) => is_true(compare("=", &v, d))?,
                None => false,
            };
            if !ok {
                return Err(VErr::Bad(format!("{}: not due when {} says", shown, r.label)));
            }
        }
        if !c.premises.is_empty() {
            return Err(VErr::Bad(format!("{}: more premises than {} has", shown, r.label)));
        }
        let cell = self.model.cell(&i.pred, &i.args).unwrap_or_default();
        for other in cell.instances {
            let o = &self.model.insts[other];
            if let Some(orule) = o.rule {
                if program.rules[orule].targets.contains(&r.label) && o.final_ == Some(IN) {
                    return Err(VErr::Bad(format!("{}: {} prevails over {}", shown, program.rules[orule].label, r.label)));
                }
            }
        }
        Ok(())
    }
}

/// A negation's or an aggregate's own variables, taking these values for a while.
fn own_values(c: &mut Checking, patterns: &[Expr], values: &[Value]) -> (Vec<Rc<str>>, Vec<(Rc<str>, Value)>) {
    let mut own: Vec<(Rc<str>, Value)> = vec![];
    for (p, v) in patterns.iter().zip(values) {
        if let Expr::Var(n) = p {
            if !c.bound.contains(n) {
                match own.iter_mut().find(|(x, _)| x == n) {
                    Some(e) => e.1 = v.clone(),
                    None => own.push((n.clone(), v.clone())),
                }
            }
        }
    }
    let before: Vec<(Rc<str>, Value)> = own.iter()
        .filter_map(|(n, _)| c.env.get(n).map(|v| (n.clone(), v.clone()))).collect();
    for (n, v) in &own {
        c.env.insert(n, v.clone());
    }
    (own.into_iter().map(|(n, _)| n).collect(), before)
}

fn restore(c: &mut Checking, saved: (Vec<Rc<str>>, Vec<(Rc<str>, Value)>)) {
    for n in &saved.0 {
        c.env.remove(n);
    }
    for (n, v) in saved.1 {
        c.env.insert(&n, v);
    }
}

/// Check each step of a proof against the text of the rule it cites.
///
/// This is separate from the search that found the proof, and does none. It checks every step
/// that is there. What it cannot check from the proof alone is that something is missing: that a
/// sum left nothing out, that no other exception applied. For absences it looks in the model's
/// tables, and so trusts them to be complete.
pub fn verify(model: &mut Model, inst: InstId) -> Result<(), BadProof> {
    let ledger = Ledger::of(&model.program);
    verify_with(model, inst, &ledger)
}

fn verify_with(model: &mut Model, inst: InstId, ledger: &Ledger) -> Result<(), BadProof> {
    let shown = model.insts[inst].to_string();
    let mut v = Verifier { program: model.program.clone(), model, done: HashSet::new(), ledger };
    match v.step(inst) {
        Ok(()) => Ok(()),
        Err(VErr::Bad(text)) => Err(BadProof(text)),
        Err(VErr::NoValue) => Err(BadProof(format!("{}: a term it reads has no value", shown))),
        Err(VErr::Eval(e)) => Err(BadProof(format!("{}: {}", shown, e))),
    }
}

// ---------------------------------------------------------------- settled cases

/// (where, what is wrong) for each expectation of a case that its outcome does not meet.
pub fn unmet(model: &mut Model) -> Vec<(Option<Where>, String)> {
    let program = model.program.clone();
    let mut out = vec![];
    if program.expects.is_empty() {
        out.push((None, "the case expects nothing".to_string()));
    }
    let mut ledger = None; // read once, if a proof is checked
    for e in &program.expects {
        let args: Vec<Value> = e.atom.args.iter().map(|a| a.lit_value().unwrap().clone()).collect();
        if let Some(wrong) = shortfall(model, e, &args, &mut ledger) {
            out.push((Some(e.where_.clone()), format!("{}: {}", show_key(&e.atom.pred, &args, None), wrong)));
        }
    }
    out
}

fn shortfall(model: &mut Model, e: &Expect, args: &[Value], ledger: &mut Option<Ledger>) -> Option<String> {
    if e.kind == "asks" {
        let asked = model.all_issues().iter().any(|i| i.pred == e.atom.pred && i.args == args);
        return if asked { None } else { Some("was not asked".into()) };
    }
    let cell = if model.program.facts.contains_key(&e.atom.pred) {
        model.cell_or_otherwise(&e.atom.pred, args)
    } else {
        model.cell(&e.atom.pred, args)
    };
    let held = cell.as_ref().map(|c| !c.holding.is_empty()).unwrap_or(false);
    let issues = cell.as_ref().map(|c| model.cell_issues(c)).unwrap_or_default();
    let winner = cell.as_ref().and_then(|c| model.winner(c));
    let sorted_texts = || {
        let mut t: Vec<String> = issues.iter().map(|i| i.text.clone()).collect();
        t.sort();
        t.join("; ")
    };
    let undecided = if held && winner.is_none() { format!("undecided: {}", sorted_texts()) } else { String::new() };
    let winner_value = || show(model.insts[winner.unwrap()].value.as_ref().unwrap());
    if e.kind == "undecided" {
        if !held {
            return Some("expected it undecided, derived nothing".into());
        }
        if undecided.is_empty() {
            return Some(format!("expected it undecided, derived {}", winner_value()));
        }
        if !e.words.is_empty() && !issues.iter().any(|i| crate::text::split(&i.text).join(" ").contains(&e.words)) {
            return Some(format!("undecided, but not on {}: {}", crate::text::repr(&e.words), sorted_texts()));
        }
        return None;
    }
    if e.kind == "none" {
        if held {
            if undecided.is_empty() && matches!(model.insts[winner.unwrap()].value, Some(Value::Bool(false))) {
                return None;
            }
            return Some(format!("expected nothing, derived {}", if undecided.is_empty() { winner_value() } else { undecided }));
        }
        if let Ok(Some(w)) = model.otherwise_instance(&e.atom.pred, args) {
            if matches!(model.insts[w].value, Some(Value::Bool(true))) {
                return Some(format!("expected nothing, derived {}", show(model.insts[w].value.as_ref().unwrap())));
            }
        }
        return None;
    }
    let want = e.atom.value.lit_value().cloned().unwrap_or(Value::Bool(true));
    let w = if held {
        if !undecided.is_empty() {
            return Some(format!("settled at {}, but {}", show(&want), undecided));
        }
        winner.unwrap()
    } else if let Ok(Some(w)) = model.otherwise_instance(&e.atom.pred, args) {
        w
    } else {
        return Some(format!("settled at {}, derived nothing", show(&want)));
    };
    let got = model.insts[w].value.clone().unwrap();
    let close = || -> Result<bool, crate::values::ValueProblem> {
        if compare("=", &got, &want)? != Tri::False {
            return Ok(true);
        }
        let Some(within) = &e.within else { return Ok(false) };
        let a = arith("-", &got, &want)?;
        let b = arith("-", &want, &got)?;
        let most = if compare(">", &b, &a)? != Tri::False { b } else { a };
        Ok(compare("<=", &most, within)? != Tri::False)
    };
    match close() {
        Ok(true) => {}
        Ok(false) => return Some(format!("settled at {}, derived {}", show(&want), show(&got))),
        Err(p) => panic!("{}", p),
    }
    let ledger = ledger.get_or_insert_with(|| Ledger::of(&model.program));
    if let Err(problem) = verify_with(model, w, ledger) {
        return Some(format!("right, but the proof fails: {}", problem));
    }
    None
}

// ---------------------------------------------------------------- comparing

#[derive(Clone, Debug, PartialEq)]
pub struct Divergence {
    pub kind: &'static str, // fact | judgment | rule
    pub what: String,
    pub ours: String,
    pub theirs: String,
}

#[derive(Clone, Debug)]
enum Standing {
    Nothing,
    Value(Value),
}

fn standing(model: &mut Model, pred: &str, args: &[Value]) -> Standing {
    match model.cell_or_otherwise(pred, args) {
        Some(c) if !c.holding.is_empty() => match model.winner(&c) {
            Some(w) => Standing::Value(model.insts[w].value.clone().unwrap()),
            None => Standing::Value(Value::Unknown),
        },
        _ => Standing::Nothing,
    }
}

fn same(a: &Standing, b: &Standing) -> bool {
    match (a, b) {
        (Standing::Nothing, Standing::Nothing) => true,
        (Standing::Nothing, _) | (_, Standing::Nothing) => false,
        (Standing::Value(x), Standing::Value(y)) => {
            if x.is_unknown() || y.is_unknown() {
                return x.is_unknown() && y.is_unknown();
            }
            compare("=", x, y).map(|t| t != Tri::False).unwrap_or(false)
        }
    }
}

/// Where two derivations of the same obligation part company.
pub fn compare_models(ours: &mut Model, theirs: &mut Model, pred: &str, args: &[Value]) -> Vec<Divergence> {
    let mut found = vec![];
    let mut seen: Vec<Key> = vec![];
    let a = standing(ours, pred, args);
    let b = standing(theirs, pred, args);
    if !same(&a, &b) {
        visit(ours, theirs, &(pred.into(), args.into()), &mut found, &mut seen);
    }
    found
}

type Evidence = (Vec<Key>, Vec<Key>);

fn evidence(model: &Model, cell: Option<&Cell>) -> Evidence {
    let mut keys: Vec<Key> = vec![];
    let mut judged: Vec<Key> = vec![];
    let add = |list: &mut Vec<Key>, k: Key| {
        if !list.contains(&k) {
            list.push(k);
        }
    };
    for &inst in cell.map(|c| c.instances.as_slice()).unwrap_or(&[]) {
        for p in &model.insts[inst].premises {
            match p {
                Ground::Read(i) => {
                    let i = &model.insts[*i];
                    add(&mut keys, (i.pred.clone(), i.args.clone()));
                }
                Ground::Total { insts, .. } => {
                    for i in insts {
                        let i = &model.insts[*i];
                        add(&mut keys, (i.pred.clone(), i.args.clone()));
                    }
                }
                Ground::Decision { pred, args, .. } => add(&mut judged, (pred.clone(), args.clone())),
                _ => {}
            }
        }
    }
    (keys, judged)
}

fn visit(ours: &mut Model, theirs: &mut Model, key: &Key, found: &mut Vec<Divergence>, seen: &mut Vec<Key>) -> bool {
    if seen.contains(key) {
        return true;
    }
    seen.push(key.clone());
    let (pred, args) = key;
    let what = show_key(pred, args, None);
    if ours.program.facts.contains_key(pred) || theirs.program.facts.contains_key(pred) {
        found.push(Divergence { kind: "fact", what, ours: fact_text(ours, pred, args), theirs: fact_text(theirs, pred, args) });
        return true;
    }
    let a = ours.cell(pred, args);
    let b = theirs.cell(pred, args);
    let (keys_a, judged_a) = evidence(ours, a.as_ref());
    let (keys_b, judged_b) = evidence(theirs, b.as_ref());
    let mut cause = false;
    let mut judged = judged_a.clone();
    for k in judged_b {
        if !judged.contains(&k) {
            judged.push(k);
        }
    }
    for k in judged {
        if ours.answer_to(&k.0, &k.1).0 != theirs.answer_to(&k.0, &k.1).0 {
            cause = true;
            if !seen.contains(&k) {
                seen.push(k.clone());
                found.push(Divergence { kind: "judgment", what: show_key(&k.0, &k.1, None),
                    ours: judgment_text(ours, &k), theirs: judgment_text(theirs, &k) });
            }
        }
    }
    let mut keys = keys_a.clone();
    for k in keys_b {
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    for k in keys {
        let x = standing(ours, &k.0, &k.1);
        let y = standing(theirs, &k.0, &k.1);
        if !same(&x, &y) {
            cause |= visit(ours, theirs, &k, found, seen);
        }
    }
    if !cause {
        found.push(Divergence { kind: "rule", what, ours: rule_text(ours, a.as_ref()), theirs: rule_text(theirs, b.as_ref()) });
    }
    true
}

fn fact_text(model: &mut Model, pred: &str, args: &[Value]) -> String {
    match model.cell(pred, args) {
        Some(c) if !c.holding.is_empty() => c.holding.iter().map(|i| {
            let inst = &model.insts[*i];
            format!("{}, {}", show(inst.value.as_ref().unwrap()), describe_event(inst.event.as_ref().unwrap()))
        }).collect::<Vec<_>>().join("; "),
        _ => "not recorded".into(),
    }
}

fn judgment_text(model: &Model, key: &Key) -> String {
    let (got, answer) = model.answer_to(&key.0, &key.1);
    match answer {
        None => "not answered".into(),
        Some(a) => {
            let a = &model.program.answers[a];
            format!("{}, by {} for {}: {}", show(&got.unwrap()), show(&a.by), show(&a.for_), a.because)
        }
    }
}

fn rule_text(model: &Model, cell: Option<&Cell>) -> String {
    match cell {
        Some(c) if !c.holding.is_empty() => c.holding.iter().map(|i| {
            let inst = &model.insts[*i];
            let v = inst.value.as_ref().unwrap();
            let shown = if v.is_unknown() { "?".to_string() } else { show(v) };
            let by = inst.rule.map(|r| model.program.rules[r].label.to_string()).unwrap_or_else(|| "assumption".into());
            format!("{} by {}", shown, by)
        }).collect::<Vec<_>>().join("; "),
        _ => "nothing follows".into(),
    }
}
