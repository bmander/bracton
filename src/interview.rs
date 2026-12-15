//! What stands between a goal and its answer: the facts still to be asked.
//!
//! A walk down the rules from the goal. Each rule that could conclude it is read premise by
//! premise, as far as what is known allows: a premise that is known to fail ends the rule, one
//! that holds binds its variables and the walk goes on, and a fact nobody has been asked about yet
//! is a question, and ends the walk down that rule until it is answered. A fact is asked of the
//! person it is about (one attested by one of its own arguments); what an authority attests is
//! taken as the record has it.
//!
//! Asked again after each answer, the questions move down the rules, until there are none: the
//! goal is then decided by what is known, as far as the rules are written. What a contradiction
//! rules out, given what is known, is not asked about.
//!
//! What the rules take every one of, as `sum of` does, is asked for until the person says there
//! is no more. Each answer is a fact; "no more" is a denial of the question, as "none" was before
//! any answer. What is counted is followed down the rules. A premise whose open arguments are not
//! what is counted is asked once.

use crate::engine::{Context, Env, EvalErr, Ground, Model, Step, IN, UNDECIDED};
use crate::lang::*;
use crate::values::{compare, show, Tri, Value};
use indexmap::IndexMap;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

pub const BRANCHES: usize = 12; // ways a premise may hold that are followed further, for each

pub type Pattern = Vec<Option<Value>>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Question {
    pub pred: Rc<str>,
    pub pattern: Pattern, // each argument's value, or None where the answer names it
    pub more: bool,       // some are answered, and every one counts: are there more?
}

/// Each (atom, aggregated) an expression or condition reads: what it aggregates, every one of
/// which counts, and the terms whose values it takes.
pub fn reads(x: &Expr) -> Vec<(Atom, bool)> {
    fn go(x: &Expr, in_list: bool, out: &mut Vec<(Atom, bool)>) {
        match x {
            Expr::Sum(s) => {
                out.push((s.atom.clone(), true));
                for p in parts_of(x) {
                    go(p, in_list, out);
                }
            }
            Expr::AggList(_, items) => {
                for item in items {
                    go(item, true, out);
                }
            }
            Expr::Lookup(p, a) => {
                out.push((Atom { pred: p.clone(), args: a.clone(), value: Expr::Wild }, in_list));
                for arg in a {
                    go(arg, in_list, out);
                }
            }
            _ => {
                for p in parts_of(x) {
                    go(p, in_list, out);
                }
            }
        }
    }
    let mut out = vec![];
    go(x, false, &mut out);
    out
}

fn decl_of<'a>(program: &'a Program, pred: &str) -> Option<&'a Decl> {
    program.facts.get(pred).or_else(|| program.terms.get(pred))
}

/// The question in words, for these arguments: the declaration's `asks`, with each argument
/// known put in its place, a choice as what it means; or, where it has none, its gloss.
pub fn wording(program: &Program, pred: &str, pattern: &[Option<Value>]) -> String {
    let Some(decl) = decl_of(program, pred) else { return pred.to_string() };
    if !decl.asks.is_empty() {
        return fill(decl, pattern, &decl.asks);
    }
    if decl.gloss.is_empty() { pred.to_string() } else { decl.gloss.clone() }
}

/// What answering none means, in words, where the declaration says: "" where it does not.
pub fn none_wording(program: &Program, pred: &str, pattern: &[Option<Value>]) -> String {
    match decl_of(program, pred) {
        Some(d) if !d.asks_none.is_empty() => fill(d, pattern, &d.asks_none),
        _ => String::new(),
    }
}

/// The words, with each {Arg} as the value known, and {Arg's} as whose: your, for you.
pub fn fill(decl: &Decl, pattern: &[Option<Value>], template: &str) -> String {
    let mut filled: HashMap<String, String> = HashMap::new();
    for (i, (a, v)) in decl.atom.args.iter().zip(pattern).enumerate() {
        let Some(name) = a.var_name() else { continue };
        let typ = decl.type_of(i);
        let text = match v {
            None => match typ {
                Some(t) if !t.note.is_empty() => t.note.clone(),
                _ => name.replace('_', " ").to_lowercase(),
            },
            Some(v) => match (typ, v) {
                (Some(t), Value::Sym(s)) if t.is("one_of") => t.label(s),
                (Some(t), _) if t.is("one_of") => t.label(&v.to_string()),
                (_, Value::Sym(s)) => s.replace('_', " "), // acme_corp, as words
                _ => show(v),
            },
        };
        filled.insert(name.to_string(), text);
    }
    if let Expr::Var(n) = &decl.atom.value {
        filled.insert(n.to_string(), n.replace('_', " ").to_lowercase());
    }
    braces().replace_all(template, |m: &regex::Captures| {
        let inner = &m[1];
        let whose = inner.ends_with("'s");
        let name = inner.strip_suffix("'s").unwrap_or(inner);
        match filled.get(name) {
            None => m[0].to_string(),
            Some(f) if whose => if f == "you" { "your".to_string() } else { format!("{}'s", f) },
            Some(f) => f.clone(),
        }
    }).to_string()
}

pub fn covers(pattern: &[Option<Value>], args: &[Option<Value>]) -> bool {
    pattern.len() == args.len() && pattern.iter().zip(args).all(|(p, a)| p.is_none() || p == a)
}

type MemoKey = (Rc<str>, Pattern, bool);

pub struct Interview<'m> {
    pub model: &'m mut Model,
    pub program: Rc<Program>,
    pub denied: Vec<(Rc<str>, Pattern)>,
    rules: HashMap<Rc<str>, Vec<usize>>,
    disappliers: HashMap<Rc<str>, Vec<usize>>,
    memo: HashMap<MemoKey, Vec<Question>>,
    pub why: IndexMap<Question, usize>, // the rule each question was first asked for
    /// The rules each question was first come to by, from the goal down: the first concludes the
    /// goal, each after the first concludes a premise of the one before, and the last asks.
    pub chain: IndexMap<Question, Vec<usize>>,
    sums: HashMap<usize, Vec<Atom>>,    // a rule: the atoms it aggregates
    walking: Vec<usize>,                // the rules being walked down, from the goal
    /// Each rule the walk stopped in to ask something, with what its variables were bound to there
    /// and the premise it stopped at (the body's length, for its value).
    pub reached: IndexMap<usize, (Env, usize)>,
}

impl<'m> Interview<'m> {
    /// `denied`: (pred, pattern) for each question answered "no" or "none".
    pub fn new(model: &'m mut Model, denied: Vec<(Rc<str>, Pattern)>) -> Interview<'m> {
        let program = model.program.clone();
        let mut rules: HashMap<Rc<str>, Vec<usize>> = HashMap::new();
        let mut disappliers: HashMap<Rc<str>, Vec<usize>> = HashMap::new();
        for (i, r) in program.rules.iter().enumerate() {
            if model.without.excludes(r) {
                continue;
            }
            if r.head.is_some() {
                rules.entry(r.key.pred.clone()).or_default().push(i);
            } else {
                disappliers.entry(r.key.pred.clone()).or_default().push(i);
            }
        }
        Interview { model, program, denied, rules, disappliers, memo: HashMap::new(), why: IndexMap::new(),
                    chain: IndexMap::new(), sums: HashMap::new(), walking: vec![], reached: IndexMap::new() }
    }

    /// A word whose law is not encoded: what it comes to is asked, and assumed.
    pub fn is_stub(&self, pred: &str) -> bool {
        self.program.terms.get(pred).map(|d| d.stub).unwrap_or(false)
    }

    /// A fact the person it is about attests: one attested by one of its own arguments. Or a
    /// stub, which only the person can fill in until its law is encoded.
    pub fn asked_of_person(&self, pred: &str) -> bool {
        if self.is_stub(pred) {
            return true;
        }
        let Some(decl) = self.program.facts.get(pred) else { return false };
        let own: HashSet<&Rc<str>> = decl.atom.args.iter().filter_map(|a| a.var_name()).collect();
        decl.attesters.iter().any(|p| matches!(p, Expr::Var(n) if own.contains(n)))
    }

    /// The questions still to be asked for pred(args), in the order the rules come to them.
    pub fn questions(&mut self, pred: &str, args: &[Option<Value>]) -> Vec<Question> {
        let mut out: Vec<Question> = vec![];
        let found = self.need(&pred.into(), args.to_vec(), &HashSet::new(), false)
            .unwrap_or_else(|e| panic!("{}", e));
        for q in found {
            if !out.contains(&q) {
                out.push(q);
            }
        }
        // a list asked for each item takes in what a narrower question of it would ask: the items
        // of one payer are among the items
        let program = self.program.clone();
        let each = |q: &Question| program.facts.get(&q.pred).map(|d| d.asks_each).unwrap_or(false);
        let all = out.clone();
        out.retain(|q| !each(q) || !all.iter().any(|w| w != q && w.pred == q.pred && covers(&w.pattern, &q.pattern)));
        out
    }

    // ---- what must be answered

    /// Whether a question must be answered for pred(args) to come to anything: whether, were it
    /// left blank, and every other question still open answered as well as it could be, pred(args)
    /// could not hold, nor a term have a value. A question it could do without may be left blank.
    pub fn required(&mut self, pred: &str, args: &[Option<Value>], q: &Question) -> bool {
        let mut memo = HashMap::new();
        !self.could(&pred.into(), &args.to_vec(), q, &mut memo, 0)
    }

    /// Whether pred(pattern) could still hold, `without` left blank and the rest of what is open
    /// answered as it would best be: so already, a fact that could be stated, or a rule for it whose
    /// premises could all hold.
    fn could(&mut self, pred: &Rc<str>, pattern: &Pattern, without: &Question,
             memo: &mut HashMap<(Rc<str>, Pattern), bool>, depth: usize) -> bool {
        if depth > 48 {
            return true; // too far down to tell: it is not held against the question
        }
        let key = (pred.clone(), pattern.clone());
        if let Some(&known) = memo.get(&key) {
            return known;
        }
        memo.insert(key.clone(), false); // a rule that comes round to itself does not make it so
        let atom = Atom {
            pred: pred.clone(),
            args: pattern.iter().map(|v| v.clone().map(Expr::Lit).unwrap_or(Expr::Wild)).collect(),
            value: Expr::Wild,
        };
        let so = matches!(self.model.lookup(&atom, &Env::default()), Ok(hits)
            if hits.iter().any(|(i, _)| matches!(self.model.insts[*i].final_, Some(IN) | Some(UNDECIDED))));
        let otherwise = (depth > 0 || !self.rules.contains_key(pred))
            && self.program.otherwise_expr(pred).is_some()
            && pattern.iter().all(|v| v.is_some());
        let could = so || otherwise || if self.program.facts.contains_key(pred) || self.is_stub(pred) {
            self.open(pred, pattern, without)
        } else {
            let program = self.program.clone();
            self.rules.get(pred).cloned().unwrap_or_default().into_iter().any(|rule| {
                bind(&program.rules[rule].key.args, pattern)
                    .map(|env| self.could_walk(rule, 0, env, without, memo, depth))
                    .unwrap_or(false)
            })
        };
        memo.insert(key, could);
        could
    }

    /// A fact that could yet be stated: one the person is asked, not answered no, and not the
    /// question left blank.
    fn open(&self, pred: &Rc<str>, pattern: &Pattern, without: &Question) -> bool {
        !self.model.without.predicates.contains(pred) && self.asked_of_person(pred)
            && !self.denied.iter().any(|(p, d)| p == pred && covers(d, pattern))
            && !(&without.pred == pred && covers(&without.pattern, pattern))
    }

    /// Whether the rule's premises from the i-th on could all hold: as the walk goes, but what is
    /// not known yet taken as it could best be, its variables left unbound.
    fn could_walk(&mut self, rule: usize, i: usize, env: Env, without: &Question,
                  memo: &mut HashMap<(Rc<str>, Pattern), bool>, depth: usize) -> bool {
        let program = self.program.clone();
        let body = &program.rules[rule].body;
        if i == body.len() {
            return true;
        }
        match &body[i] {
            Premise::Scoped(lit, scope) => {
                let mut step = Step::new(env.clone());
                let Ok(context) = Context::resolve(&lit.pred, scope, |e| self.model.eval(e, &mut step)) else {
                    return self.could_walk(rule, i + 1, env, without, memo, depth);
                };
                let pattern = self.pattern(&lit.args, &env);
                let mut inner = Interview::new(self.model.child(Rc::new(context)), self.denied.clone());
                inner.could(&lit.pred, &pattern, without, &mut HashMap::new(), depth + 1)
                    && self.could_walk(rule, i + 1, env, without, memo, depth)
            }
            Premise::Atom(lit) => {
                if let Ok(hits) = self.model.lookup(lit, &env) {
                    let open: Vec<Env> = hits.into_iter()
                        .filter(|(inst, _)| matches!(self.model.insts[*inst].final_, Some(IN) | Some(UNDECIDED)))
                        .take(BRANCHES).map(|(_, e)| e).collect();
                    for nxt in open {
                        if self.could_walk(rule, i + 1, nxt, without, memo, depth) {
                            return true;
                        }
                    }
                }
                // or as it could yet be, by an answer not given
                let pattern = self.pattern(&lit.args, &env);
                self.could(&lit.pred, &pattern, without, memo, depth + 1)
                    && self.could_walk(rule, i + 1, env, without, memo, depth)
            }
            Premise::Not(atom, where_) => {
                if let Ok(hits) = self.model.lookup(atom, &env) {
                    let mut found_hit = false;
                    for (inst, nxt) in hits {
                        found_hit = true;
                        if self.model.insts[inst].final_ == Some(IN)
                            && matches!(self.model.verdicts(where_, &nxt), Ok(v) if !v.contains(&Tri::False)) {
                            return false; // it is so: the rule cannot hold
                        }
                    }
                    if !found_hit && matches!(atom.value, Expr::Implicit) {
                        if let Ok(Some(def)) = self.model.by_default(atom, &Step::new(env.clone())) {
                            if matches!(def.premises.last(), Some(Ground::Otherwise { .. }))
                                && matches!(self.model.verdicts(where_, &def.env), Ok(v) if !v.contains(&Tri::False)) {
                                let pattern = self.pattern(&atom.args, &env);
                                let could_deny = (self.program.facts.contains_key(&atom.pred) || self.is_stub(&atom.pred))
                                    && self.open(&atom.pred, &pattern, without);
                                if !could_deny {
                                    return false;
                                }
                            }
                        }
                    }
                }
                self.could_walk(rule, i + 1, env, without, memo, depth)
            }
            Premise::Judged(..) => self.could_walk(rule, i + 1, env, without, memo, depth),
            Premise::Cond(c) => {
                // what it reads that could yet be otherwise: an aggregate of what could still be
                // stated, or a term not yet known; then it could be as it needs to be
                for (atom, aggregated) in reads(c) {
                    let pattern = self.pattern(&atom.args, &env);
                    let known = matches!(self.model.lookup(&atom, &env), Ok(h) if !h.is_empty());
                    let more = aggregated && (self.program.facts.contains_key(&atom.pred) && self.open(&atom.pred, &pattern, without)
                        || self.rules.contains_key(&atom.pred));
                    if more || !known {
                        if !aggregated && !self.could(&atom.pred, &pattern, without, memo, depth + 1) {
                            return false;
                        }
                        return self.could_walk(rule, i + 1, env, without, memo, depth);
                    }
                }
                if let Some((n, choices)) = one_of_binding(c) {
                    if !env.contains(n) {
                        for rhs in choices {
                            if let Ok(v) = self.model.eval(rhs, &mut Step::new(env.clone())) {
                                let mut more = env.clone();
                                more.insert(n, v);
                                if self.could_walk(rule, i + 1, more, without, memo, depth) {
                                    return true;
                                }
                            } else if self.could_walk(rule, i + 1, env.clone(), without, memo, depth) {
                                return true;
                            }
                        }
                        return false;
                    }
                }
                if let Expr::Cmp(op, left, right) = c {
                    let attempt = (|| -> Result<Option<Env>, EvalErr> {
                        let r = self.model.eval(right, &mut Step::new(env.clone()))?;
                        if let (true, Expr::Var(n)) = (*op == "=", &**left) {
                            if !env.contains(n) {
                                let mut more = env.clone();
                                more.insert(n, r);
                                return Ok(Some(more));
                            }
                        }
                        let l = self.model.eval(left, &mut Step::new(env.clone()))?;
                        if compare(op, &l, &r)? == Tri::False {
                            return Ok(None);
                        }
                        Ok(Some(env.clone()))
                    })();
                    return match attempt {
                        Ok(Some(next)) => self.could_walk(rule, i + 1, next, without, memo, depth),
                        Ok(None) => false,
                        Err(_) => self.could_walk(rule, i + 1, env, without, memo, depth), // cannot tell yet
                    };
                }
                if let Ok(Tri::False) = self.model.condition(c, &mut Step::new(env.clone())) {
                    return false;
                }
                self.could_walk(rule, i + 1, env, without, memo, depth)
            }
        }
    }

    // ---- the walk

    fn need(&mut self, pred: &Rc<str>, pattern: Pattern, visiting: &HashSet<MemoKey>, every: bool)
        -> Result<Vec<Question>, EvalErr> {
        let (pattern, every) = self.each(pred, pattern, every);
        let key: MemoKey = (pred.clone(), pattern.clone(), every);
        if let Some(found) = self.memo.get(&key) {
            return Ok(found.clone());
        }
        if visiting.contains(&key) {
            return Ok(vec![]);
        }
        if pattern.iter().all(|v| v.is_some()) {
            let args: Vec<Value> = pattern.iter().map(|v| v.clone().unwrap()).collect();
            if (!self.model.bindings.is_empty() && self.model.bindings.contains_key(&(pred.clone(), args.clone().into())))
                || self.model.ruled_out(pred, &args) {
                self.memo.insert(key, vec![]); // already assumed or ruled out
                return Ok(vec![]);
            }
        }
        if self.program.facts.contains_key(pred) || self.is_stub(pred) {
            let found = self.fact(pred, &pattern, every)?;
            self.memo.insert(key, found.clone());
            return Ok(found);
        }
        let mut visiting = visiting.clone();
        visiting.insert(key.clone());
        let mut found: Vec<Question> = vec![];
        let program = self.program.clone();
        let mut list = self.rules.get(pred).cloned().unwrap_or_default();
        if let Some(d) = self.disappliers.get(pred) {
            list.extend(d.iter().copied());
        }
        for &rule in &list {
            let r = &program.rules[rule];
            if let Some(env) = bind(&r.key.args, &pattern) {
                // what is counted, in this rule: the variables of its conclusion left open
                let counted: BTreeSet<Rc<str>> = r.key.args.iter().zip(&pattern)
                    .filter(|(_, v)| every && v.is_none())
                    .filter_map(|(p, _)| p.var_name().cloned()).collect();
                self.walking.push(rule);
                let walked = self.walk(rule, 0, env, &mut found, &visiting, &counted);
                self.walking.pop();
                walked?;
            }
        }
        self.memo.insert(key, found.clone());
        Ok(found)
    }

    /// A fact that `asks each` is asked for as a list: each argument that names one of a list of
    /// values (a kind of income) is left open, whichever of them the rule reads, and every item counts.
    fn each(&self, pred: &Rc<str>, pattern: Pattern, every: bool) -> (Pattern, bool) {
        let Some(decl) = self.program.facts.get(pred).filter(|d| d.asks_each) else { return (pattern, every) };
        let open = pattern.into_iter().enumerate().map(|(i, v)| {
            let choice = decl.types.get(i).and_then(|t| t.as_ref()).map(|t| &*t.kind == "one_of").unwrap_or(false);
            if choice { None } else { v }
        }).collect();
        (open, true)
    }

    fn fact(&mut self, pred: &Rc<str>, pattern: &Pattern, every: bool) -> Result<Vec<Question>, EvalErr> {
        if self.model.without.predicates.contains(pred) || !self.asked_of_person(pred) {
            return Ok(vec![]); // as the record has it
        }
        if self.denied.iter().any(|(p, d)| p == pred && covers(d, pattern)) {
            return Ok(vec![]); // none, or no more
        }
        let atom = Atom {
            pred: pred.clone(),
            args: pattern.iter().map(|v| v.clone().map(Expr::Lit).unwrap_or(Expr::Wild)).collect(),
            value: Expr::Wild,
        };
        if !self.model.lookup(&atom, &Env::default())?.is_empty() {
            // answered; but where every one counts and the answer names some, there may be more
            if every && pattern.iter().any(|v| v.is_none()) {
                return Ok(vec![Question { pred: pred.clone(), pattern: pattern.clone(), more: true }]);
            }
            return Ok(vec![]);
        }
        Ok(vec![Question { pred: pred.clone(), pattern: pattern.clone(), more: false }])
    }

    fn pattern(&mut self, args: &[Expr], env: &Env) -> Pattern {
        args.iter().map(|a| {
            if a.is_wild() {
                return None;
            }
            match self.model.eval(a, &mut Step::new(env.clone())) {
                Ok(v) if !v.is_unknown() => Some(v),
                _ => None,
            }
        }).collect()
    }

    /// What a premise needs: every way it holds, where it is aggregated or where an argument it
    /// leaves open is one that is counted.
    fn needs(&mut self, atom: &Atom, env: &Env, visiting: &HashSet<MemoKey>, counted: &BTreeSet<Rc<str>>,
             aggregated: bool) -> Result<Vec<Question>, EvalErr> {
        let pattern = self.pattern(&atom.args, env);
        let every = aggregated || atom.args.iter().zip(&pattern)
            .any(|(a, v)| v.is_none() && matches!(a, Expr::Var(n) if counted.contains(n)));
        self.need(&atom.pred, pattern, visiting, every)
    }

    /// Whether the rule aggregates the atom, as well as requiring it: a sum's guard.
    fn summed(&mut self, rule: usize, atom: &Atom) -> bool {
        let program = self.program.clone();
        let list = self.sums.entry(rule).or_insert_with(|| {
            let r = &program.rules[rule];
            let mut exprs: Vec<&Expr> = r.body.iter().filter_map(|p| match p {
                Premise::Cond(c) => Some(c),
                _ => None,
            }).collect();
            if let Some(h) = &r.head {
                exprs.push(&h.value);
            }
            exprs.into_iter().flat_map(reads).filter(|(_, aggregated)| *aggregated).map(|(a, _)| a).collect()
        });
        list.iter().any(|a| a.pred == atom.pred && a.args == atom.args)
    }

    /// Whether the walk down the rule waits for an answer: it does not wait on "are there more?",
    /// but goes on with what is known, so that what turns on each answer is asked too.
    fn ask(&mut self, asked: Vec<Question>, found: &mut Vec<Question>, rule: usize, at: usize, env: &Env) -> bool {
        if !asked.is_empty() {
            self.reached.entry(rule).or_insert_with(|| (env.clone(), at));
        }
        for q in &asked {
            self.why.entry(q.clone()).or_insert(rule);
            if !self.chain.contains_key(q) {
                self.chain.insert(q.clone(), self.walking.clone());
            }
        }
        let waits = asked.iter().any(|q| !q.more);
        found.extend(asked);
        waits
    }

    /// The walk down the body of a rule, from its i-th premise.
    fn walk(&mut self, rule: usize, i: usize, env: Env, found: &mut Vec<Question>, visiting: &HashSet<MemoKey>,
            counted: &BTreeSet<Rc<str>>) -> Result<(), EvalErr> {
        let program = self.program.clone();
        let body = &program.rules[rule].body;
        if i == body.len() {
            // the terms its value reads, as `A * factor(2020, Y)` does
            if let Some(h) = &program.rules[rule].head {
                for (atom, aggregated) in reads(&h.value) {
                    let asked = self.needs(&atom, &env, visiting, counted, aggregated)?;
                    self.ask(asked, found, rule, i, &env);
                }
            }
            return Ok(());
        }
        match &body[i] {
            Premise::Scoped(lit, scope) => {
                for b in scope.assuming.iter().chain([lit]) {
                    for x in b.args.iter().chain([&b.value]) {
                        for (atom, aggregated) in reads(x) {
                            let asked = self.needs(&atom, &env, visiting, counted, aggregated)?;
                            if self.ask(asked, found, rule, i, &env) {
                                return Ok(());
                            }
                        }
                    }
                }
                let mut step = Step::new(env.clone());
                let Ok(context) = Context::resolve(&lit.pred, scope, |e| self.model.eval(e, &mut step)) else {
                    return Ok(());
                };
                let mut inner = Interview::new(self.model.child(Rc::new(context)), self.denied.clone());
                let asked = inner.needs(lit, &env, &HashSet::new(), counted, false)?;
                if self.ask(asked, found, rule, i, &env) {
                    return Ok(());
                }
                for (next, failed) in self.model.scoped_steps(lit, scope, Step::new(env))?.into_iter().take(BRANCHES) {
                    if failed.is_none() {
                        self.walk(rule, i + 1, next.env, found, visiting, counted)?;
                    }
                }
                Ok(())
            }
            Premise::Atom(lit) => {
                for expr in lit.args.iter().chain([&lit.value]) {
                    for (atom, aggregated) in reads(expr) {
                        let asked = self.needs(&atom, &env, visiting, counted, aggregated)?;
                        if self.ask(asked, found, rule, i, &env) {
                            return Ok(());
                        }
                    }
                }
                let summed = self.summed(rule, lit);
                let asked = self.needs(lit, &env, visiting, counted, summed)?;
                // left blank, a fact with a value otherwise takes it: the walk goes on with that
                let default = match self.model.lookup(lit, &env) {
                    Ok(h) if h.is_empty() => self.model.by_default(lit, &Step::new(env.clone())).ok().flatten(),
                    _ => None,
                };
                if self.ask(asked, found, rule, i, &env) && default.is_none() {
                    return Ok(());
                }
                if let Some(step) = default {
                    return self.walk(rule, i + 1, step.env, found, visiting, counted);
                }
                let hits = match self.model.lookup(lit, &env) {
                    Ok(h) => h,
                    Err(EvalErr::Problem(_)) => return Ok(()),
                    Err(e) => return Err(e),
                };
                let open: Vec<(usize, Env)> = hits.into_iter()
                    .filter(|(inst, _)| matches!(self.model.insts[*inst].final_, Some(IN) | Some(UNDECIDED)))
                    .take(BRANCHES).collect();
                for (_, nxt) in open {
                    self.walk(rule, i + 1, nxt, found, visiting, counted)?;
                }
                Ok(())
            }
            Premise::Not(atom, where_) => {
                for expr in atom.args.iter().chain([&atom.value]) {
                    for (inner, aggregated) in reads(expr) {
                        let asked = self.needs(&inner, &env, visiting, counted, aggregated)?;
                        if self.ask(asked, found, rule, i, &env) {
                            return Ok(());
                        }
                    }
                }
                let pattern = self.pattern(&atom.args, &env);
                let asked = self.need(&atom.pred, pattern, visiting, false)?;
                if self.ask(asked, found, rule, i, &env) {
                    return Ok(());
                }
                if let Ok(hits) = self.model.lookup(atom, &env) {
                    let mut found_hit = false;
                    for (inst, nxt) in hits {
                        found_hit = true;
                        if self.model.insts[inst].final_ == Some(IN) {
                            match self.model.verdicts(where_, &nxt) {
                                Ok(v) if !v.contains(&Tri::False) => return Ok(()), // it is so: the rule cannot hold
                                Ok(_) => {}
                                Err(_) => break,
                            }
                        }
                    }
                    if !found_hit && matches!(atom.value, Expr::Implicit) {
                        if let Ok(Some(def)) = self.model.by_default(atom, &Step::new(env.clone())) {
                            if matches!(def.premises.last(), Some(Ground::Otherwise { .. }))
                                && matches!(self.model.verdicts(where_, &def.env), Ok(v) if !v.contains(&Tri::False)) {
                                return Ok(());
                            }
                        }
                    }
                }
                self.walk(rule, i + 1, env, found, visiting, counted)
            }
            Premise::Judged(atom, _) => {
                for expr in atom.args.iter().chain([&atom.value]) {
                    for (inner, aggregated) in reads(expr) {
                        let asked = self.needs(&inner, &env, visiting, counted, aggregated)?;
                        if self.ask(asked, found, rule, i, &env) {
                            return Ok(());
                        }
                    }
                }
                self.walk(rule, i + 1, env, found, visiting, counted)
            }
            Premise::Cond(c) => {
                // what it aggregates, and the terms whose values it reads, come first
                for (atom, aggregated) in reads(c) {
                    let asked = self.needs(&atom, &env, visiting, counted, aggregated)?;
                    if self.ask(asked, found, rule, i, &env) {
                        return Ok(());
                    }
                }
                if let Some((n, choices)) = one_of_binding(c) {
                    if !env.contains(n) {
                        for rhs in choices {
                            if let Ok(v) = self.model.eval(rhs, &mut Step::new(env.clone())) {
                                let mut more = env.clone();
                                more.insert(n, v);
                                self.walk(rule, i + 1, more, found, visiting, counted)?;
                            }
                        }
                        return Ok(());
                    }
                }
                if let Expr::Cmp(op, left, right) = c {
                    let attempt = (|| -> Result<Option<Env>, EvalErr> {
                        let r = self.model.eval(right, &mut Step::new(env.clone()))?;
                        if let (true, Expr::Var(n)) = (*op == "=", &**left) {
                            if !env.contains(n) {
                                let mut more = env.clone();
                                more.insert(n, r);
                                return Ok(Some(more));
                            }
                        }
                        let l = self.model.eval(left, &mut Step::new(env.clone()))?;
                        if compare(op, &l, &r)? == Tri::False {
                            return Ok(None);
                        }
                        Ok(Some(env.clone()))
                    })();
                    return match attempt {
                        Ok(Some(next)) => self.walk(rule, i + 1, next, found, visiting, counted),
                        Ok(None) => Ok(()),
                        Err(_) => self.walk(rule, i + 1, env, found, visiting, counted), // cannot tell yet
                    };
                }
                if let Ok(Tri::False) = self.model.condition(c, &mut Step::new(env.clone())) {
                    return Ok(());
                }
                self.walk(rule, i + 1, env, found, visiting, counted)
            }
        }
    }
}

fn bind(params: &[Expr], pattern: &[Option<Value>]) -> Option<Env> {
    let mut env = Env::default();
    for (p, v) in params.iter().zip(pattern) {
        let Some(v) = v else { continue };
        match p {
            Expr::Wild => continue,
            Expr::Var(n) => {
                if let Some(old) = env.get(n) {
                    if old != v {
                        return None;
                    }
                }
                env.insert(n, v.clone());
            }
            Expr::Lit(x) => {
                if let Ok(Tri::False) = compare("=", x, v) {
                    return None;
                }
            }
            Expr::Implicit => {
                if let Ok(Tri::False) = compare("=", &Value::Bool(true), v) {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(env)
}
