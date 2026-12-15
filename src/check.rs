//! The checks made before anything is run.

use crate::lang::*;
use crate::types::mismatch;
use crate::values::{show, Value};
use indexmap::IndexMap;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

pub type Names = BTreeSet<Rc<str>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Read,
    Scoped,
    Judged,
}

/// The expressions and conditions directly inside one.
pub fn parts_of(x: &Expr) -> Vec<&Expr> {
    match x {
        Expr::Bin(_, l, r) | Expr::Cmp(_, l, r) => vec![l, r],
        Expr::Call(_, a) | Expr::Lookup(_, a) | Expr::AggList(_, a) | Expr::Either(a) | Expr::Both(a) => a.iter().collect(),
        _ => vec![],
    }
}

pub fn variables(x: &Expr) -> Names {
    let mut out = Names::new();
    add_variables(x, &mut out);
    out
}

fn add_variables(x: &Expr, out: &mut Names) {
    match x {
        Expr::Var(n) => {
            out.insert(n.clone());
        }
        Expr::Sum(_) => {} // its free variables are its own
        _ => {
            for p in parts_of(x) {
                add_variables(p, out);
            }
        }
    }
}

pub fn atom_variables(a: &Atom) -> Names {
    let mut out = variables(&a.value);
    for x in &a.args {
        add_variables(x, &mut out);
    }
    out
}

pub fn args_variables(args: &[Expr]) -> Names {
    let mut out = Names::new();
    for x in args {
        add_variables(x, &mut out);
    }
    out
}

/// Every variable written, as often as it is written.
pub fn occurrences(x: &Expr, out: &mut Vec<Rc<str>>) {
    match x {
        Expr::Var(n) => out.push(n.clone()),
        Expr::Sum(s) => {
            atom_occurrences(&s.atom, out);
            for w in &s.where_ {
                occurrences(w, out);
            }
            if let Some(by) = &s.by {
                occurrences(by, out);
            }
            if let Some(at) = &s.at {
                occurrences(at, out);
            }
        }
        _ => {
            for p in parts_of(x) {
                occurrences(p, out);
            }
        }
    }
}

pub fn atom_occurrences(a: &Atom, out: &mut Vec<Rc<str>>) {
    for x in &a.args {
        occurrences(x, out);
    }
    occurrences(&a.value, out);
}

pub fn premise_occurrences(p: &Premise, out: &mut Vec<Rc<str>>) {
    match p {
        Premise::Atom(a) => atom_occurrences(a, out),
        Premise::Scoped(a, scope) => {
            atom_occurrences(a, out);
            for binding in &scope.assuming {
                atom_occurrences(binding, out);
            }
        }
        Premise::Not(a, w) => {
            atom_occurrences(a, out);
            for x in w {
                occurrences(x, out);
            }
        }
        Premise::Judged(a, _) => atom_occurrences(a, out),
        Premise::Cond(c) => occurrences(c, out),
    }
}

/// A variable written once matches anything and joins nothing. It is usually a symbol without
/// its colon, so it is refused; `_` or a name starting with `_` says it is meant.
pub fn check_singletons(r: &Rule) -> LResult<()> {
    let mut left = BTreeSet::new(); // a disapplying rule's key arguments that its targets supply
    if r.head.is_none() {
        let mut inside = vec![];
        for b in &r.body {
            premise_occurrences(b, &mut inside);
        }
        let mut key = vec![];
        atom_occurrences(&r.key, &mut key);
        left = key.into_iter().filter(|n| !inside.contains(n)).collect();
    }
    let mut all = vec![];
    atom_occurrences(r.head.as_ref().unwrap_or(&r.key), &mut all);
    for b in &r.body {
        premise_occurrences(b, &mut all);
    }
    for x in [&r.due, &r.at].into_iter().flatten() {
        occurrences(x, &mut all);
    }
    let mut counts: BTreeMap<Rc<str>, usize> = BTreeMap::new();
    for n in all {
        *counts.entry(n).or_default() += 1;
    }
    let once: Vec<String> = counts.iter()
        .filter(|(n, k)| **k == 1 && !n.starts_with('_') && !left.contains(*n))
        .map(|(n, _)| n.to_string()).collect();
    if !once.is_empty() {
        return Err(LangError::at(&r.where_, format!("in {}, {} {} written only once. For a symbol write :name; to \
            match anything write _", r.label, once.join(", "), if once.len() == 1 { "is" } else { "are" })));
    }
    Ok(())
}

/// As written, with what is known filled in.
pub fn show_expr(x: &Expr, env: &dyn Fn(&str) -> Option<Value>) -> String {
    match x {
        Expr::Var(n) => env(n).map(|v| show(&v)).unwrap_or_else(|| n.to_string()),
        Expr::Lit(v) => show(v),
        Expr::Implicit => "yes".into(),
        Expr::Bin(op, l, r) | Expr::Cmp(op, l, r) => format!("{} {} {}", show_expr(l, env), op, show_expr(r, env)),
        Expr::Call(f, a) | Expr::Lookup(f, a) => {
            format!("{}({})", f, a.iter().map(|x| show_expr(x, env)).collect::<Vec<_>>().join(", "))
        }
        Expr::AggList(kind, a) => {
            format!("{} of ({})", kind, a.iter().map(|x| show_expr(x, env)).collect::<Vec<_>>().join(", "))
        }
        Expr::Either(o) => o.iter().map(|c| show_expr(c, env)).collect::<Vec<_>>().join(" or "),
        Expr::Both(p) => p.iter().map(|c| match c {
            Expr::Either(_) => format!("({})", show_expr(c, env)),
            _ => show_expr(c, env),
        }).collect::<Vec<_>>().join(" and "),
        _ => "_".into(),
    }
}

pub fn no_env(_: &str) -> Option<Value> {
    None
}

/// Every expression and condition within one, itself first, and those in its aggregates'
/// conditions.
pub fn inside(x: &Expr) -> Vec<&Expr> {
    let mut out = vec![];
    add_inside(x, &mut out);
    out
}

fn add_inside<'a>(x: &'a Expr, out: &mut Vec<&'a Expr>) {
    out.push(x);
    if let Expr::Sum(s) = x {
        for w in &s.where_ {
            add_inside(w, out);
        }
        if let Some(by) = &s.by {
            add_inside(by, out);
        }
        if let Some(at) = &s.at {
            add_inside(at, out);
        }
    }
    for p in parts_of(x) {
        add_inside(p, out);
    }
}

pub fn sums(x: &Expr) -> Vec<&Rc<Agg>> {
    inside(x).into_iter().filter_map(|y| if let Expr::Sum(s) = y { Some(s) } else { None }).collect()
}

pub fn lookups(x: &Expr) -> Vec<(&Rc<str>, &Vec<Expr>)> {
    inside(x).into_iter().filter_map(|y| if let Expr::Lookup(p, a) = y { Some((p, a)) } else { None }).collect()
}

/// Every (atom, role) an expression or condition reads: what it aggregates, and the terms whose
/// values it takes.
pub fn expr_atoms(x: &Expr, out: &mut Vec<(Atom, Role)>) {
    for y in inside(x) {
        match y {
            Expr::Sum(s) => out.push((s.atom.clone(), Role::Read)),
            Expr::Lookup(p, a) => out.push((Atom { pred: p.clone(), args: a.clone(), value: Expr::Wild }, Role::Read)),
            _ => {}
        }
    }
}

/// Every (atom, role) a premise reads.
pub fn lit_atoms(lit: &Premise) -> Vec<(Atom, Role)> {
    let mut out = vec![];
    lit_parts(lit, &mut |pred, args, value, role| {
        let value = value.cloned().unwrap_or(Expr::Wild);
        out.push((Atom { pred: pred.clone(), args: args.to_vec(), value }, role))
    });
    out
}

/// The predicates a premise reads, without copying them.
pub fn lit_reads(lit: &Premise, preds: &mut dyn FnMut(&str, Role)) {
    lit_parts(lit, &mut |pred, _, _, role| preds(pred, role));
}

/// Called with the predicate, arguments and value of an atom read, and how it is read.
type AtomParts<'a> = dyn FnMut(&Rc<str>, &[Expr], Option<&Expr>, Role) + 'a;

/// `X = a or X = b` (including `X = one of (a, b)`): the variable and each value it may take.
pub fn one_of_binding(c: &Expr) -> Option<(&Rc<str>, Vec<&Expr>)> {
    let Expr::Either(parts) = c else { return None };
    let mut var: Option<&Rc<str>> = None;
    let mut choices = vec![];
    for p in parts {
        let Expr::Cmp("=", left, right) = p else { return None };
        let Expr::Var(n) = &**left else { return None };
        match var {
            None => var = Some(n),
            Some(v) if v != n => return None,
            _ => {}
        }
        choices.push(&**right);
    }
    var.map(|v| (v, choices))
}

/// The predicate, arguments and value of each atom a premise reads, and how: what lit_atoms
/// gives, without copying it. A term read in an expression has no value written.
fn lit_parts(lit: &Premise, f: &mut AtomParts) {
    let exprs = |x: &Expr, f: &mut AtomParts| {
        for y in inside(x) {
            match y {
                Expr::Sum(s) => f(&s.atom.pred, &s.atom.args, Some(&s.atom.value), Role::Read),
                Expr::Lookup(p, a) => f(p, a, None, Role::Read),
                _ => {}
            }
        }
    };
    match lit {
        Premise::Atom(a) | Premise::Scoped(a, _) => {
            let mut role = Role::Read;
            if let Premise::Scoped(_, scope) = lit {
                role = Role::Scoped;
                for binding in &scope.assuming {
                    for x in binding.args.iter().chain([&binding.value]) {
                        exprs(x, f);
                    }
                }
            }
            for x in a.args.iter().chain([&a.value]) {
                exprs(x, f);
            }
            f(&a.pred, &a.args, Some(&a.value), role);
        }
        Premise::Not(a, w) => {
            for x in a.args.iter().chain([&a.value]) {
                exprs(x, f);
            }
            f(&a.pred, &a.args, Some(&a.value), Role::Read);
            for x in w {
                exprs(x, f);
            }
        }
        Premise::Judged(a, _) => {
            for x in a.args.iter().chain([&a.value]) {
                exprs(x, f);
            }
            f(&a.pred, &a.args, Some(&a.value), Role::Judged);
        }
        Premise::Cond(c) => exprs(c, f),
    }
}

pub fn body_atoms(body: &[Premise]) -> Vec<(Atom, Role)> {
    body.iter().flat_map(lit_atoms).collect()
}

/// Every (atom, role) the rule reads: in its premises, and in its value and due date.
pub fn rule_atoms(rule: &Rule) -> Vec<(Atom, Role)> {
    let mut out = body_atoms(&rule.body);
    for part in [rule.head.as_ref().map(|h| &h.value), rule.due.as_ref()].into_iter().flatten() {
        expr_atoms(part, &mut out);
    }
    out
}

/// The variables a premise gives values to, for the premises after it.
pub fn binds(lit: &Premise) -> Names {
    match lit {
        Premise::Atom(a) | Premise::Scoped(a, _) => atom_variables(a),
        Premise::Judged(a, _) => match &a.value {
            Expr::Var(n) => [n.clone()].into_iter().collect(),
            _ => Names::new(),
        },
        Premise::Cond(Expr::Cmp("=", l, _)) => match &**l {
            Expr::Var(n) => [n.clone()].into_iter().collect(),
            _ => Names::new(),
        },
        Premise::Cond(c) => match one_of_binding(c) {
            Some((n, _)) => [n.clone()].into_iter().collect(),
            None => Names::new(),
        },
        _ => Names::new(),
    }
}

/// Predicates whose values are more than yes or no.
pub fn valued_predicates(program: &Program) -> BTreeSet<Rc<str>> {
    let mut out = BTreeSet::new();
    for table in [&program.facts, &program.terms] {
        for (pred, d) in table {
            if matches!(d.atom.value, Expr::Var(_)) && !d.value_type.as_ref().map(|t| t.is("yes_or_no")).unwrap_or(false) {
                out.insert(pred.clone());
            }
        }
    }
    for r in &program.rules {
        if let Some(h) = &r.head {
            if !program.facts.contains_key(&h.pred) && !program.terms.contains_key(&h.pred) {
                let plain = matches!(h.value, Expr::Unencoded | Expr::Implicit | Expr::Lit(Value::Bool(_)));
                if !plain {
                    out.insert(h.pred.clone());
                }
            }
        }
    }
    out
}

/// A premise written without a value, about something that has values, says it has one.
fn read_implicit_values(program: &mut Program) {
    let valued = valued_predicates(program);
    let fix = |a: &mut Atom| {
        if matches!(a.value, Expr::Implicit) && valued.contains(&a.pred) {
            a.value = Expr::Wild;
        }
    };
    for r in program.rules.iter_mut() {
        for b in r.body.iter_mut() {
            match b {
                Premise::Atom(a) | Premise::Scoped(a, _) | Premise::Not(a, _) => fix(a),
                _ => {}
            }
        }
    }
    for c in program.contradictions.iter_mut() {
        for b in c.body.iter_mut() {
            match b {
                Premise::Atom(a) | Premise::Scoped(a, _) | Premise::Not(a, _) => fix(a),
                _ => {}
            }
        }
    }
}

pub fn check(program: &mut Program) -> LResult<()> {
    read_implicit_values(program);
    // A ground boolean denial is exactly an attestation of "no". In particular,
    // opposing attestations must go through the ordinary dispute machinery.
    let valued = valued_predicates(program);
    for mut e in std::mem::take(&mut program.denials) {
        let decls = if e.is_assumption() { &program.terms } else { &program.facts };
        need_declared(&e.atom, &e.where_, decls)?;
        let d = &decls[&e.atom.pred];
        if e.is_assumption() && !d.stub {
            return Err(LangError::at(&e.where_, format!("only a stub may be assumed, and {} is not one", e.atom.pred)));
        }
        if let Some(why) = type_trouble(Some(d), &e.atom, false) {
            return Err(LangError::at(&e.where_, why));
        }
        if !valued.contains(&e.atom.pred) && !e.atom.args.iter().any(|a| a.lit_value().unwrap().is_any()) {
            e.atom.value = Expr::Lit(Value::Bool(false));
            if e.is_assumption() { program.assumptions.push(e) } else { program.events.push(e) }
        } else {
            program.denials.push(e);
        }
    }
    let mut concluded: IndexMap<Rc<str>, usize> =
        program.terms.iter().map(|(p, d)| (p.clone(), d.atom.args.len())).collect();
    for r in &program.rules {
        let known = *concluded.entry(r.key.pred.clone()).or_insert(r.key.args.len());
        if known != r.key.args.len() {
            return Err(LangError::at(&r.where_, format!("{} has {} argument(s) elsewhere", r.key.pred, known)));
        }
        if program.facts.contains_key(&r.key.pred) || program.judgments.contains_key(&r.key.pred) {
            return Err(LangError::at(&r.where_, format!("{} is declared as something attested, so a rule cannot \
                conclude it", r.key.pred)));
        }
        if program.terms.get(&r.key.pred).map(|d| d.stub).unwrap_or(false) {
            return Err(LangError::at(&r.where_, format!("{} is a stub, whose law is not encoded: to encode it, \
                declare it a term", r.key.pred)));
        }
        if &*r.key.pred == "owes" && r.key.args.len() != 4 {
            return Err(LangError::at(&r.where_, "owes(Debtor, Creditor, Kind, Period)"));
        }
    }
    {
        let mut all: BTreeSet<&Rc<str>> = BTreeSet::new();
        all.extend(program.facts.keys());
        all.extend(program.judgments.keys());
        all.extend(program.terms.keys());
        for pred in all {
            let n = [&program.facts, &program.judgments, &program.terms].iter().filter(|t| t.contains_key(pred)).count();
            if n > 1 {
                return Err(LangError::plain(format!("{} is declared twice, as different things", pred)));
            }
        }
    }

    let by_label = labels(&program.rules);
    expand_overrides_all(program, &by_label);
    for r in &program.rules {
        for lit in &r.body {
            let Premise::Scoped(_, scope) = lit else { continue };
            let fail = |why| LangError::at(&r.where_, why);
            for label in &scope.without.rules {
                if !by_label.contains_key(label) {
                    return Err(fail(format!("without: no rule named {}", label)));
                }
            }
            for p in &scope.without.predicates {
                if !concluded.contains_key(p) && !program.facts.contains_key(p) {
                    return Err(fail(format!("without: nothing declares or concludes {}", p)));
                }
            }
            for b in &scope.assuming {
                let Some(d) = program.declared(&b.pred) else {
                    return Err(fail(format!("assuming: nothing declares {}", b.pred)));
                };
                if b.args.len() != d.atom.args.len() {
                    return Err(fail(format!("assuming: {} takes {} argument(s)", b.pred, d.atom.args.len())));
                }
                if d.over.is_some() || program.ranges.contains_key(&b.pred) {
                    return Err(fail(format!("assuming: {} is defined over time or by ranges", b.pred)));
                }
                if let Some(why) = assumption_trouble(d, b) {
                    return Err(fail(format!("assuming: {}", why)));
                }
            }
        }
    }
    let denials: Vec<Rule> = program.contradictions.iter().map(|c| c.as_rule()).collect();
    for r in program.rules.iter().chain(&denials) {
        for (atom, role) in rule_atoms(r) {
            let arity;
            if role == Role::Judged {
                let Some(j) = program.judgments.get(&atom.pred) else {
                    return Err(LangError::at(&r.where_, format!("{} is not declared as a judgment", atom.pred)));
                };
                arity = j.atom.args.len();
                let asks_value = j.asks_value();
                let implicit = matches!(atom.value, Expr::Implicit);
                if asks_value && implicit {
                    return Err(LangError::at(&r.where_, format!("{} is answered with a value: write judged {}(...) = V",
                        atom.pred, atom.pred)));
                }
                if !asks_value && !implicit {
                    return Err(LangError::at(&r.where_, format!("{} is answered yes or no", atom.pred)));
                }
            } else if let Some(f) = program.facts.get(&atom.pred) {
                arity = f.atom.args.len();
            } else if let Some(n) = concluded.get(&atom.pred) {
                arity = *n;
            } else if program.judgments.contains_key(&atom.pred) {
                return Err(LangError::at(&r.where_, format!("{} is a judgment; write 'judged {}(...)'", atom.pred, atom.pred)));
            } else {
                return Err(LangError::at(&r.where_, format!("nothing declares or concludes {}", atom.pred)));
            }
            if arity != atom.args.len() {
                return Err(LangError::at(&r.where_, format!("{} takes {} argument(s)", atom.pred, arity)));
            }
        }
        check_targets(program, r, &by_label)?;
        if !r.key.pred.is_empty() {
            // a contradiction speaks of no one in particular
            check_parties(program, r)?;
        }
    }

    program.demand = infer_demand(program);
    let demand = program.demand.clone();
    program.hybrid = infer_hybrid(program, &demand);
    for p in &demand {
        if let Some(d) = program.terms.get_mut(p) {
            d.given = true;
        }
    }
    for r in program.rules.iter().chain(&denials) {
        check_safety(r, &demand)?;
        check_singletons(r)?;
    }
    check_attack_cycles(&by_label, &program.rules)?;
    close_priorities(program, &by_label);
    program.order = dependency_order(program)?;
    program.scopes = scope_plans(program)?;
    for r in &program.rules {
        check_over(program, r)?;
    }

    for e in &program.events {
        need_declared(&e.atom, &e.where_, &program.facts)?;
    }
    for a in &program.answers {
        need_declared(&a.atom, &a.where_, &program.judgments)?;
    }
    for c in &program.challenges {
        need_declared(&c.atom, &c.where_, &program.judgments)?;
    }
    for a in &program.assumptions {
        let d = program.terms.get(&a.atom.pred);
        if !d.map(|d| d.stub).unwrap_or(false) {
            return Err(LangError::at(&a.where_, format!("only a stub may be assumed, and {} is not one", a.atom.pred)));
        }
        if a.atom.args.len() != d.unwrap().atom.args.len() {
            return Err(LangError::at(&a.where_, format!("wrong number of arguments to {}", a.atom.pred)));
        }
    }
    for e in &program.expects {
        let known = if e.kind == "asks" {
            program.judgments.contains_key(&e.atom.pred)
        } else {
            program.facts.contains_key(&e.atom.pred) || concluded.contains_key(&e.atom.pred)
        };
        if !known {
            return Err(LangError::at(&e.where_, format!("nothing declares or concludes {}", e.atom.pred)));
        }
    }
    check_types(program)
}

fn need_declared(atom: &Atom, place: &crate::where_::Where, table: &IndexMap<Rc<str>, Decl>) -> LResult<()> {
    let Some(d) = table.get(&atom.pred) else {
        return Err(LangError::at(place, format!("{} is not declared", atom.pred)));
    };
    if atom.args.len() != d.atom.args.len() {
        return Err(LangError::at(place, format!("wrong number of arguments to {}", atom.pred)));
    }
    Ok(())
}

pub fn labels(rules: &[Rule]) -> IndexMap<Rc<str>, Vec<usize>> {
    let mut by_label: IndexMap<Rc<str>, Vec<usize>> = IndexMap::new();
    for (i, r) in rules.iter().enumerate() {
        by_label.entry(r.label.clone()).or_default().push(i);
    }
    by_label
}

/// Why the written values of an atom do not fit its declaration, or None.
pub fn type_trouble(decl: Option<&Decl>, atom: &Atom, with_value: bool) -> Option<String> {
    let decl = decl?;
    if atom.args.len() != decl.atom.args.len() {
        return None;
    }
    let mut pairs: Vec<(&Expr, Option<&crate::types::Type>, &Expr)> = decl.atom.args.iter().enumerate()
        .map(|(i, p)| (p, decl.type_of(i), &atom.args[i])).collect();
    if with_value && matches!(decl.atom.value, Expr::Var(_)) {
        pairs.push((&decl.atom.value, decl.value_type.as_ref(), &atom.value));
    }
    for (param, typ, given) in pairs {
        if let Expr::Lit(v) = given {
            if !v.is_any() {
                let name = param.var_name().map(|n| n.to_string()).unwrap_or_default();
                if let Some(why) = mismatch(&name, typ, v) {
                    return Some(format!("{}: {}", atom.pred, why));
                }
            }
        }
        if let Expr::Implicit = given {
            let name = param.var_name().map(|n| n.to_string()).unwrap_or_default();
            if let Some(why) = mismatch(&name, typ, &Value::Bool(true)) {
                return Some(format!("{}: {}", atom.pred, why));
            }
        }
    }
    None
}

pub fn assumption_trouble(d: &Decl, b: &Atom) -> Option<String> {
    if matches!(d.atom.value, Expr::Var(_)) {
        if matches!(b.value, Expr::Implicit) {
            return Some(format!("{} needs a value", b.pred));
        }
    } else if matches!(&b.value, Expr::Lit(v) if !matches!(v, Value::Bool(_))) {
        return Some(format!("{} takes yes or no", b.pred));
    }
    type_trouble(Some(d), b, true)
}

/// Every value written down fits the declared type of its place.
fn check_types(program: &Program) -> LResult<()> {
    let need = |place: &crate::where_::Where, decl: Option<&Decl>, atom: &Atom, with_value: bool| -> LResult<()> {
        match type_trouble(decl, atom, with_value) {
            Some(why) => Err(LangError::at(place, why)),
            None => Ok(()),
        }
    };
    for e in &program.events {
        need(&e.where_, program.facts.get(&e.atom.pred), &e.atom, true)?;
    }
    for d in program.facts.values().chain(program.terms.values()) {
        if let Some(Expr::Lit(v)) = &d.otherwise {
            let name = d.atom.value.var_name().map(|n| n.to_string()).unwrap_or_default();
            if let Some(why) = crate::types::mismatch(&name, d.value_type.as_ref(), v) {
                return Err(LangError::at(&d.where_, format!("otherwise: {}", why)));
            }
        }
    }
    for (pred, (_, expr, place)) in &program.table_otherwise {
        if program.gap_tables.contains_key(pred)
            || program.terms.get(pred).map(|d| d.otherwise.is_some()).unwrap_or(false) {
            return Err(LangError::at(place, format!("{} is given a value otherwise twice", pred)));
        }
        if let (Some(d), Expr::Lit(v)) = (program.terms.get(pred), expr) {
            let name = d.atom.value.var_name().map(|n| n.to_string()).unwrap_or_default();
            if let Some(why) = crate::types::mismatch(&name, d.value_type.as_ref(), v) {
                return Err(LangError::at(place, format!("otherwise: {}", why)));
            }
        }
    }
    for a in &program.assumptions {
        need(&a.where_, program.terms.get(&a.atom.pred), &a.atom, true)?;
    }
    for a in &program.answers {
        need(&a.where_, program.judgments.get(&a.atom.pred), &a.atom, false)?;
    }
    for c in &program.challenges {
        need(&c.where_, program.judgments.get(&c.atom.pred), &c.atom, false)?;
    }
    for a in &program.answers {
        let Some(d) = program.judgments.get(&a.atom.pred) else { continue };
        if d.asks_value() {
            if matches!(a.answer, Value::Bool(_)) {
                return Err(LangError::at(&a.where_, format!("{} is answered with a value, not yes or no", a.atom.pred)));
            }
            let atom = Atom { pred: a.atom.pred.clone(), args: a.atom.args.clone(), value: Expr::Lit(a.answer.clone()) };
            need(&a.where_, Some(d), &atom, true)?;
        } else if !matches!(a.answer, Value::Bool(_)) {
            return Err(LangError::at(&a.where_, "an answer is yes or no"));
        }
    }
    for e in &program.expects {
        need(&e.where_, program.declared(&e.atom.pred), &e.atom, e.kind == "value")?;
    }
    let denials: Vec<Rule> = program.contradictions.iter().map(|c| c.as_rule()).collect();
    for r in program.rules.iter().chain(&denials) {
        // A value written in a premise that cannot fit could never match.
        let mut atoms: Vec<Atom> = rule_atoms(r).into_iter().map(|(a, _)| a).collect();
        if let Some(h) = &r.head {
            atoms.push(h.clone());
        }
        for atom in &atoms {
            need(&r.where_, program.declared(&atom.pred), atom, true)?;
        }
        need(&r.where_, program.declared(&r.key.pred), &r.key, false)?;
    }
    Ok(())
}

/// The variables of a rule's key that its premises give no value to before they are needed.
pub fn head_unbound(r: &Rule, demand: &BTreeSet<Rc<str>>) -> Names {
    head_unbound_with(r, demand, &BTreeSet::new())
}

fn head_unbound_with(r: &Rule, demand: &BTreeSet<Rc<str>>, soft: &BTreeSet<Rc<str>>) -> Names {
    if r.head.is_none() {
        return Names::new();
    }
    let mut bound = Names::new();
    let mut needed = Names::new();
    let key = atom_variables(&r.key);
    let mut need_from = |vars: Names, bound: &Names| {
        for v in vars {
            if !bound.contains(&v) && key.contains(&v) {
                needed.insert(v);
            }
        }
    };
    for lit in &r.body {
        for (atom, _) in lit_atoms(lit) {
            // reading such a term before its arguments are known
            if demand.contains(&atom.pred)
                || (soft.contains(&atom.pred) && !atom.args.iter().any(|a| a.is_wild()) && !atom.value.is_wild()) {
                need_from(args_variables(&atom.args), &bound);
            }
        }
        match lit {
            Premise::Atom(a) | Premise::Scoped(a, _) => {
                if let Premise::Scoped(_, scope) = lit {
                    for b in &scope.assuming {
                        need_from(atom_variables(b), &bound);
                    }
                }
                let no_bind = demand.contains(&a.pred)
                    || (soft.contains(&a.pred) && !a.args.iter().any(|x| x.is_wild()) && !a.value.is_wild());
                if no_bind {
                    if let Expr::Var(n) = &a.value {
                        bound.insert(n.clone());
                    }
                } else {
                    for x in a.args.iter().chain([&a.value]) {
                        if let Expr::Var(n) = x {
                            bound.insert(n.clone());
                        }
                    }
                }
            }
            Premise::Not(a, where_) => {
                if where_.is_empty() {
                    need_from(atom_variables(a), &bound);
                } else {
                    let local = atom_variables(a);
                    for w in where_ {
                        need_from(variables(w).difference(&local).cloned().collect(), &bound);
                    }
                }
            }
            Premise::Judged(a, _) => {
                need_from(args_variables(&a.args), &bound);
                if !matches!(a.value, Expr::Var(_)) {
                    need_from(variables(&a.value), &bound);
                }
                bound.extend(binds(lit));
            }
            Premise::Cond(Expr::Cmp(_, left, right)) => {
                need_from(variables(right), &bound);
                if binds(lit).is_empty() {
                    need_from(variables(left), &bound);
                } else if let Expr::Var(n) = &**left {
                    if bound.contains(n) {
                        need_from(variables(left), &bound);
                    }
                }
                bound.extend(binds(lit));
            }
            Premise::Cond(c) => {
                if let Some((n, choices)) = one_of_binding(c) {
                    if !bound.contains(n) {
                        for rhs in choices {
                            need_from(variables(rhs), &bound);
                        }
                        bound.insert(n.clone());
                    } else {
                        need_from(variables(c), &bound);
                    }
                } else {
                    need_from(variables(c), &bound);
                    bound.extend(binds(lit));
                }
            }
        }
    }
    needed.extend(key.difference(&bound).cloned());
    needed
}

/// The predicates worked out for the arguments they are read with, when they are read.
pub fn infer_demand(program: &Program) -> BTreeSet<Rc<str>> {
    let mut read: BTreeSet<Rc<str>> = BTreeSet::new();
    for r in &program.rules {
        for (a, role) in rule_atoms(r) {
            if role != Role::Judged {
                read.insert(a.pred);
            }
        }
    }
    for c in &program.contradictions {
        for (a, role) in body_atoms(&c.body) {
            if role != Role::Judged {
                read.insert(a.pred);
            }
        }
    }
    for e in &program.expects {
        read.insert(e.atom.pred.clone());
    }
    let mut demand: BTreeSet<Rc<str>> = BTreeSet::new();
    loop {
        let mut more = demand.clone();
        for r in &program.rules {
            let p = &r.key.pred;
            let decl = program.terms.get(p);
            if !more.contains(p) && !head_unbound(r, &more).is_empty() && (read.contains(p) || decl.is_some())
                && &**p != "owes" && !program.facts.contains_key(p)
                && !decl.map(|d| d.over.is_some()).unwrap_or(false) {
                more.insert(p.clone());
            }
        }
        if more == demand {
            return demand;
        }
        demand = more;
    }
}

/// Predicates that can be evaluated eagerly (for open reads) AND on demand for ground arguments
/// because a rule's head variables are only bound by `otherwise`-defaulted or other hybrid premises.
pub fn infer_hybrid(program: &Program, demand: &BTreeSet<Rc<str>>) -> BTreeSet<Rc<str>> {
    let mut soft: BTreeSet<Rc<str>> = BTreeSet::new();
    for (p, d) in program.facts.iter().chain(&program.terms) {
        if d.otherwise.is_some() {
            soft.insert(p.clone());
        }
    }
    for p in program.table_otherwise.keys() {
        soft.insert(p.clone());
    }
    let mut hybrid: BTreeSet<Rc<str>> = BTreeSet::new();
    loop {
        let mut more = hybrid.clone();
        for r in &program.rules {
            let p = &r.key.pred;
            let decl = program.terms.get(p);
            if demand.contains(p) || more.contains(p) || &**p == "owes"
                || program.facts.contains_key(p) || program.ranges.contains_key(p)
                || decl.map(|d| d.over.is_some()).unwrap_or(false) {
                continue;
            }
            if !head_unbound_with(r, demand, &soft).is_empty() {
                more.insert(p.clone());
                soft.insert(p.clone());
            }
        }
        if more == hybrid {
            return hybrid;
        }
        hybrid = more;
    }
}

/// Reading the body top to bottom, every variable is bound before it is used.
pub fn check_safety(r: &Rule, demand: &BTreeSet<Rc<str>>) -> LResult<()> {
    let mut bound: Names = if demand.contains(&r.key.pred) { args_variables(&r.key.args) } else { Names::new() };
    let fail = |text: String| LangError::at(&r.where_, text);
    let need = |bound: &Names, names: Names, what: &str| -> LResult<()> {
        let missing: Vec<String> = names.difference(bound).map(|n| n.to_string()).collect();
        if !missing.is_empty() {
            return Err(fail(format!("in {}, {} has no value in {}", r.label, missing.join(", "), what)));
        }
        Ok(())
    };
    let no_lookups = |x: Option<&Expr>, place: &str| -> LResult<()> {
        if let Some(x) = x {
            if let Some((p, _)) = lookups(x).first() {
                return Err(fail(format!("in {}, {}(...) is read in {}: read it as a premise of its own, or in a \
                    condition", r.label, p, place)));
            }
        }
        Ok(())
    };
    let check_lookups = |x: &Expr| -> LResult<()> {
        for (p, a) in lookups(x) {
            if a.iter().any(|a| a.is_wild()) {
                return Err(fail(format!("in {}, {}(...) is read for its value, so with all its arguments", r.label, p)));
            }
        }
        Ok(())
    };
    let check_sums = |bound: &Names, x: &Expr| -> LResult<()> {
        check_lookups(x)?;
        for s in sums(x) {
            let local = atom_variables(&s.atom);
            for a in s.atom.args.iter().chain([&s.atom.value]) {
                no_lookups(Some(a), &format!("what {} of reads", s.kind))?;
            }
            for w in &s.where_ {
                need(bound, variables(w).difference(&local).cloned().collect(), "a sum")?;
            }
            if let Some(by) = &s.by {
                need(bound, variables(by).difference(&local).cloned().collect(), &format!("what the {} is by", s.kind))?;
            }
            if let Some(at) = &s.at {
                need(bound, variables(at), "what the marginal is at")?;
            }
        }
        Ok(())
    };
    let need_given = |bound: &Names, atom: &Atom| -> LResult<()> {
        if demand.contains(&atom.pred) {
            if atom.args.iter().any(|a| a.is_wild()) {
                return Err(fail(format!("in {}, {} is worked out for the arguments it is read with, so it is read \
                    with all of them", r.label, atom.pred)));
            }
            need(bound, args_variables(&atom.args),
                &format!("{}, which is worked out for the arguments it is read with", atom.pred))?;
        }
        Ok(())
    };

    for a in &r.key.args {
        no_lookups(Some(a), "the arguments of the conclusion")?;
    }
    no_lookups(r.at.as_ref(), "the date it is in force at")?;
    for lit in &r.body {
        for (atom, _) in lit_atoms(lit) {
            need_given(&bound, &atom)?;
        }
        match lit {
            Premise::Atom(atom) | Premise::Scoped(atom, _) | Premise::Not(atom, _) | Premise::Judged(atom, _) => {
                for a in atom.args.iter().chain([&atom.value]) {
                    check_sums(&bound, a)?;
                }
            }
            _ => {}
        }
        match lit {
            Premise::Atom(atom) | Premise::Scoped(atom, _) => {
                if let Premise::Scoped(_, scope) = lit {
                    for b in &scope.assuming {
                        need(&bound, atom_variables(b), "an assumption")?;
                        for x in b.args.iter().chain([&b.value]) {
                            if inside(x).iter().any(|y| matches!(y, Expr::Wild | Expr::Unencoded | Expr::Lit(Value::Any))) {
                                return Err(fail(format!("assuming {} needs a concrete key and value", b.pred)));
                            }
                            check_sums(&bound, x)?;
                        }
                    }
                }
                for a in atom.args.iter().chain([&atom.value]) {
                    if !matches!(a, Expr::Var(_)) {
                        need(&bound, variables(a), &atom.pred)?;
                    }
                }
            }
            Premise::Not(atom, where_) => {
                let what = format!("not {}", atom.pred);
                if where_.is_empty() {
                    need(&bound, atom_variables(atom), &what)?;
                } else {
                    for a in atom.args.iter().chain([&atom.value]) {
                        if !lookups(a).is_empty() || !sums(a).is_empty() {
                            need(&bound, variables(a), &what)?;
                        }
                    }
                }
                for w in where_ {
                    check_sums(&bound, w)?;
                    need(&bound, variables(w).difference(&atom_variables(atom)).cloned().collect(), &what)?;
                }
            }
            Premise::Judged(atom, _) => {
                let what = format!("judged {}", atom.pred);
                need(&bound, args_variables(&atom.args), &what)?;
                if !matches!(atom.value, Expr::Var(_)) {
                    need(&bound, variables(&atom.value), &what)?;
                }
            }
            Premise::Cond(c @ Expr::Cmp(_, left, right)) => {
                check_sums(&bound, c)?;
                need(&bound, variables(right), "a comparison")?;
                if binds(lit).is_empty() {
                    need(&bound, variables(left), "a comparison")?;
                }
            }
            Premise::Cond(c) => {
                check_sums(&bound, c)?;
                if let Some((n, choices)) = one_of_binding(c) {
                    if !bound.contains(n) {
                        for rhs in choices {
                            need(&bound, variables(rhs), "a choice")?;
                        }
                    } else {
                        need(&bound, variables(c), "a condition joined by and or or")?;
                    }
                } else {
                    need(&bound, variables(c), "a condition joined by and or or")?;
                }
            }
        }
        bound.extend(binds(lit));
    }
    // A rule that only takes another out of play may leave the key's other arguments to whatever
    // that rule concludes.
    if let Some(h) = &r.head {
        check_sums(&bound, &h.value)?;
    }
    let concluded = match &r.head {
        Some(h) => atom_variables(h),
        None => atom_variables(&r.key).intersection(&bound).cloned().collect(),
    };
    need(&bound, concluded, "the conclusion")?;
    if let Some(due) = &r.due {
        check_sums(&bound, due)?;
        need(&bound, variables(due), "the due date")?;
    }
    if let Some(at) = &r.at {
        need(&bound, variables(at), "the date it is in force at")?;
    }
    Ok(())
}

/// Where the rule first reads one of preds, or the length of its body if it reads none.
pub fn first_read(r: &Rule, preds: &[Rc<str>]) -> usize {
    for (i, lit) in r.body.iter().enumerate() {
        let mut found = false;
        lit_reads(lit, &mut |p, role| {
            if role == Role::Read && preds.iter().any(|x| &**x == p) {
                found = true;
            }
        });
        if found {
            return i;
        }
    }
    r.body.len()
}

/// A rule for something that rests on itself, or on the terms worked out with it, over time must
/// know the time before it looks at any of them.
fn check_over(program: &Program, r: &Rule) -> LResult<()> {
    let Some(over) = program.terms.get(&r.key.pred).and_then(|d| d.over) else {
        return Ok(());
    };
    let single = vec![r.key.pred.clone()];
    let group = program.groups.get(&r.key.pred).unwrap_or(&single);
    let split = first_read(r, group);
    if split == r.body.len() {
        return Ok(());
    }
    let mut bound = Names::new();
    for b in &r.body[..split] {
        bound.extend(binds(b));
    }
    let time = &r.key.args[over];
    if !variables(time).is_subset(&bound) || time.is_wild() {
        let mut read: Option<Rc<str>> = None;
        lit_parts(&r.body[split], &mut |pred, _, _, _| {
            if read.is_none() && group.contains(pred) {
                read = Some(pred.clone());
            }
        });
        let read = read.unwrap();
        return Err(LangError::at(&r.where_, format!("{} reads {} before it knows {}, the time it rests on earlier values of",
            r.label, read, show_expr(time, &no_env))));
    }
    Ok(())
}

/// A contract speaks only of its own parties: they are the first two arguments.
fn check_parties(program: &Program, r: &Rule) -> LResult<()> {
    let source = &program.sources[r.ruleset];
    if source.kind != "contract" {
        return Ok(());
    }
    for a in r.key.args.iter().take(2) {
        let ok = matches!(a, Expr::Lit(v) if source.parties.contains(v));
        if !ok {
            let names: Vec<String> = source.parties.iter().map(|p| p.to_string()).collect();
            return Err(LangError::at(&r.where_, format!("a contract between {} can only speak of them", names.join(" and "))));
        }
    }
    if r.key.args.len() < 2 {
        return Err(LangError::at(&r.where_, format!("{} does not say which parties it concerns", r.key.pred)));
    }
    Ok(())
}

/// A rule written with `overrides all` or `disapplies all for ...` targets every other concluding
/// rule for its predicate that does not itself override all or already override it.
fn expand_overrides_all(program: &mut Program, by_label: &IndexMap<Rc<str>, Vec<usize>>) {
    let mut rev: HashMap<Rc<str>, Vec<Rc<str>>> = HashMap::new();
    for r in &program.rules {
        for t in &r.targets {
            rev.entry(t.clone()).or_default().push(r.label.clone());
        }
    }
    let above_of = |label: &Rc<str>| -> BTreeSet<Rc<str>> {
        let mut seen = BTreeSet::new();
        let mut stack = vec![label.clone()];
        while let Some(cur) = stack.pop() {
            if let Some(parents) = rev.get(&cur) {
                for p in parents {
                    if seen.insert(p.clone()) {
                        stack.push(p.clone());
                    }
                }
            }
        }
        seen
    };
    let n = program.rules.len();
    for i in 0..n {
        if !program.rules[i].overrides_all {
            continue;
        }
        let pred = program.rules[i].key.pred.clone();
        let my_label = program.rules[i].label.clone();
        let mine_rs = program.rules[i].ruleset;
        let above = above_of(&my_label);
        let mut added: Vec<Rc<str>> = vec![];
        for (label, idxs) in by_label {
            if label == &my_label || above.contains(label) {
                continue;
            }
            let fits = idxs.iter().any(|&j| {
                let t = &program.rules[j];
                if t.key.pred != pred || t.head.is_none() || t.overrides_all {
                    return false;
                }
                let mine = &program.sources[mine_rs];
                let theirs = &program.sources[t.ruleset];
                if mine.kind == "contract" && theirs.kind == "public" && !t.waivable {
                    return false;
                }
                if mine.kind == "contract" && theirs.kind == "contract" && t.ruleset != mine_rs {
                    let a: std::collections::HashSet<&Value> = theirs.parties.iter().collect();
                    let b: std::collections::HashSet<&Value> = mine.parties.iter().collect();
                    if a != b {
                        return false;
                    }
                }
                true
            });
            if fits && !program.rules[i].targets.contains(label) {
                added.push(label.clone());
            }
        }
        program.rules[i].targets.extend(added);
    }
}

fn check_targets(program: &Program, r: &Rule, by_label: &IndexMap<Rc<str>, Vec<usize>>) -> LResult<()> {
    for label in &r.targets {
        let Some(targets) = by_label.get(label) else {
            return Err(LangError::at(&r.where_, format!("there is no rule {}", label)));
        };
        let mine = &program.sources[r.ruleset];
        for &i in targets {
            let t = &program.rules[i];
            if t.key.pred != r.key.pred {
                return Err(LangError::at(&r.where_, format!("{} speaks of {}, but {} of {}", r.label, r.key.pred, label, t.key.pred)));
            }
            let theirs = &program.sources[t.ruleset];
            if mine.kind == "contract" && theirs.kind == "public" && !t.waivable {
                return Err(LangError::at(&r.where_, format!("a contract cannot set aside {}: that rule is not marked waivable", label)));
            }
            if mine.kind == "contract" && theirs.kind == "contract" && t.ruleset != r.ruleset {
                let a: std::collections::HashSet<&Value> = theirs.parties.iter().collect();
                let b: std::collections::HashSet<&Value> = mine.parties.iter().collect();
                if a != b {
                    return Err(LangError::at(&r.where_, format!("{} is between other parties", label)));
                }
            }
        }
    }
    Ok(())
}

fn check_attack_cycles(by_label: &IndexMap<Rc<str>, Vec<usize>>, rules: &[Rule]) -> LResult<()> {
    let mut done: std::collections::HashSet<Rc<str>> = Default::default();
    fn visit(label: &Rc<str>, path: &mut Vec<Rc<str>>, done: &mut std::collections::HashSet<Rc<str>>,
             by_label: &IndexMap<Rc<str>, Vec<usize>>, rules: &[Rule]) -> LResult<()> {
        if done.contains(label) {
            return Ok(());
        }
        if let Some(i) = path.iter().position(|p| p == label) {
            let mut circle: Vec<String> = path[i..].iter().map(|s| s.to_string()).collect();
            circle.push(label.to_string());
            return Err(LangError::plain(format!("rules override each other in a circle: {}", circle.join(" > "))));
        }
        for &r in &by_label[label] {
            for t in &rules[r].targets {
                path.push(label.clone());
                let result = visit(t, path, done, by_label, rules);
                path.pop();
                result?;
            }
        }
        done.insert(label.clone());
        Ok(())
    }
    for label in by_label.keys() {
        visit(label, &mut vec![], &mut done, by_label, rules)?;
    }
    Ok(())
}

/// A result that replaces another also prevails over whatever that one would have replaced.
fn close_priorities(program: &mut Program, by_label: &IndexMap<Rc<str>, Vec<usize>>) {
    let concludes = |label: &Rc<str>, rules: &[Rule]| by_label[label].iter().any(|&i| rules[i].head.is_some());
    let mut done: HashMap<Rc<str>, BTreeSet<Rc<str>>> = HashMap::new();
    fn closed(label: &Rc<str>, done: &mut HashMap<Rc<str>, BTreeSet<Rc<str>>>, rules: &[Rule],
              by_label: &IndexMap<Rc<str>, Vec<usize>>) -> BTreeSet<Rc<str>> {
        if !done.contains_key(label) {
            done.insert(label.clone(), BTreeSet::new());
            let concludes = |l: &Rc<str>| by_label[l].iter().any(|&i| rules[i].head.is_some());
            for &r in &by_label[label] {
                for t in &rules[r].targets {
                    done.get_mut(label).unwrap().insert(t.clone());
                    if rules[r].head.is_some() && concludes(t) {
                        let more: Vec<Rc<str>> = closed(t, done, rules, by_label).into_iter()
                            .filter(|u| concludes(u)).collect();
                        done.get_mut(label).unwrap().extend(more);
                    }
                }
            }
        }
        done[label].clone()
    }
    for i in 0..program.rules.len() {
        let r = &program.rules[i];
        if r.head.is_none() || r.targets.is_empty() {
            continue;
        }
        let mut extra = BTreeSet::new();
        for t in r.targets.clone() {
            if concludes(&t, &program.rules) {
                extra.extend(closed(&t, &mut done, &program.rules, by_label));
            }
        }
        let mut targets = program.rules[i].targets.clone();
        for u in extra {
            if concludes(&u, &program.rules) && !targets.contains(&u) {
                targets.push(u);
            }
        }
        program.rules[i].targets = targets;
    }
}

/// Only run the part of the program needed by a scoped read. Running all the rules again
/// would also run the caller, even when the suspended rule cut the only path back to it.
#[derive(Clone, Debug, Default)]
pub struct ScopePlan {
    pub predicates: Names,
    pub contradictions: BTreeSet<usize>,
}

type Plans = HashMap<(Rc<str>, Exclusions), ScopePlan>;

fn scope_plans(program: &Program) -> LResult<Plans> {
    fn visit(program: &Program, rules: &HashMap<&str, Vec<&Rule>>, target: &Rc<str>, without: Exclusions,
             plans: &mut Plans, active: &mut Vec<(Rc<str>, Exclusions)>) -> LResult<()> {
        let key = (target.clone(), without);
        if plans.contains_key(&key) {
            return Ok(());
        }
        if active.contains(&key) {
            return Err(LangError::plain(format!("circular definition: scoped read of {} still depends on itself", target)));
        }
        active.push(key.clone());
        let mut plan = ScopePlan::default();
        let mut todo = vec![target.clone()];
        while let Some(pred) = todo.pop() {
            if !plan.predicates.insert(pred.clone()) {
                continue;
            }
            if let Some(group) = program.groups.get(&pred) {
                todo.extend(group.iter().cloned());
            }
            for r in rules.get(&*pred).into_iter().flatten() {
                if key.1.excludes(r) {
                    continue;
                }
                for (a, role) in rule_atoms(r) {
                    if role == Role::Read {
                        todo.push(a.pred);
                    }
                }
                for lit in &r.body {
                    if let Premise::Scoped(a, scope) = lit {
                        visit(program, rules, &a.pred, key.1.including(&scope.without), plans, active)?;
                    }
                }
            }
            // A contradiction can leave a premise undecided. Include the other premises
            // that can make it so, even when the target never reads them directly.
            for (i, c) in program.contradictions.iter().enumerate() {
                let atoms = body_atoms(&c.body);
                if atoms.iter().any(|(a, _)| a.pred == pred) && plan.contradictions.insert(i) {
                    todo.extend(atoms.into_iter().filter(|(_, role)| *role == Role::Read).map(|(a, _)| a.pred));
                }
            }
        }
        active.pop();
        plans.insert(key, plan);
        Ok(())
    }

    let mut plans = Plans::new();
    let mut rules: HashMap<&str, Vec<&Rule>> = HashMap::new();
    let mut roots = vec![];
    for r in &program.rules {
        rules.entry(&r.key.pred).or_default().push(r);
        for lit in &r.body {
            if let Premise::Scoped(a, scope) = lit {
                roots.push((&a.pred, &scope.without));
            }
        }
    }
    for (pred, without) in roots {
        visit(program, &rules, pred, without.clone(), &mut plans, &mut vec![])?;
    }
    Ok(plans)
}

/// Predicates so that each comes after those it rests on.
fn dependency_order(program: &mut Program) -> LResult<Vec<Rc<str>>> {
    let mut deps: IndexMap<Rc<str>, BTreeSet<Rc<str>>> = IndexMap::new();
    for p in program.facts.keys().chain(program.terms.keys()) {
        deps.entry(p.clone()).or_default();
    }
    let over: BTreeSet<Rc<str>> = program.terms.iter().filter(|(_, d)| d.over.is_some()).map(|(p, _)| p.clone()).collect();
    for r in &program.rules {
        deps.entry(r.key.pred.clone()).or_default();
        for (atom, role) in rule_atoms(r) {
            if role == Role::Read {
                deps.get_mut(&r.key.pred).unwrap().insert(atom.pred);
            }
        }
    }
    let all: Vec<Rc<str>> = deps.keys().cloned().collect();
    for p in all {
        for d in deps[&p].clone() {
            deps.entry(d).or_default();
        }
    }

    // Tarjan's strongly connected components, iteratively.
    let mut index: HashMap<Rc<str>, usize> = HashMap::new();
    let mut low: HashMap<Rc<str>, usize> = HashMap::new();
    let mut on: std::collections::HashSet<Rc<str>> = Default::default();
    let mut stack: Vec<Rc<str>> = vec![];
    let mut comps: Vec<Vec<Rc<str>>> = vec![];
    let mut counter = 0;
    let keys: Vec<Rc<str>> = deps.keys().cloned().collect();
    for root in keys {
        if index.contains_key(&root) {
            continue;
        }
        let mut work: Vec<(Rc<str>, Vec<Rc<str>>, usize)> = vec![(root.clone(), deps[&root].iter().cloned().collect(), 0)];
        index.insert(root.clone(), counter);
        low.insert(root.clone(), counter);
        counter += 1;
        stack.push(root.clone());
        on.insert(root.clone());
        while !work.is_empty() {
            let top = work.len() - 1;
            let (node, list, pos) = &mut work[top];
            let node = node.clone();
            if *pos >= list.len() {
                work.pop();
                if let Some(parent) = work.last() {
                    let l = low[&parent.0].min(low[&node]);
                    low.insert(parent.0.clone(), l);
                }
                if low[&node] == index[&node] {
                    let mut comp = vec![];
                    loop {
                        let x = stack.pop().unwrap();
                        on.remove(&x);
                        let last = x == node;
                        comp.push(x);
                        if last {
                            break;
                        }
                    }
                    comp.sort();
                    comps.push(comp);
                }
                continue;
            }
            let nxt = list[*pos].clone();
            *pos += 1;
            if !index.contains_key(&nxt) {
                index.insert(nxt.clone(), counter);
                low.insert(nxt.clone(), counter);
                counter += 1;
                stack.push(nxt.clone());
                on.insert(nxt.clone());
                let list = deps[&nxt].iter().cloned().collect();
                work.push((nxt, list, 0));
            } else if on.contains(&nxt) {
                let l = low[&node].min(index[&nxt]);
                low.insert(node, l);
            }
        }
    }
    let mut order = vec![];
    let mut groups = IndexMap::new();
    for comp in comps {
        let circular = comp.len() > 1 || deps[&comp[0]].contains(&comp[0]);
        if circular && !comp.iter().all(|p| over.contains(p)) {
            return Err(LangError::plain(format!("circular definition: {}", circle(&comp, &deps, &over))));
        }
        if circular || over.contains(&comp[0]) {
            for p in &comp {
                groups.insert(p.clone(), comp.clone());
            }
        }
        order.extend(comp);
    }
    program.groups = groups;
    Ok(order)
}

/// A way round a circle of predicates, through one not declared `over` if there is one.
fn circle(comp: &[Rc<str>], deps: &IndexMap<Rc<str>, BTreeSet<Rc<str>>>, over: &BTreeSet<Rc<str>>) -> String {
    let start = comp.iter().find(|p| !over.contains(*p)).unwrap_or(&comp[0]).clone();
    let mut back: HashMap<Rc<str>, Option<Rc<str>>> = HashMap::new();
    back.insert(start.clone(), None);
    let mut queue = std::collections::VecDeque::from([start.clone()]);
    while let Some(node) = queue.pop_front() {
        for d in &deps[&node] {
            if *d == start {
                if node == start {
                    return format!("{} <- {}", start, start);
                }
                let mut path = vec![node.clone()];
                while let Some(Some(b)) = back.get(path.last().unwrap()) {
                    path.push(b.clone());
                }
                let mut out: Vec<String> = vec![start.to_string()];
                out.extend(path.iter().rev().skip(1).map(|s| s.to_string()));
                out.push(start.to_string());
                return out.join(" <- ");
            }
            if comp.contains(d) && !back.contains_key(d) {
                back.insert(d.clone(), Some(node.clone()));
                queue.push_back(d.clone());
            }
        }
    }
    comp.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(" <- ")
}
