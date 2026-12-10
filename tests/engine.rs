//! The engine: exemptions and overtime under the FLSA, employment taxes, what decides a cell,
//! what the language refuses, values with units, and that what is called decided is so.
//! (The document's example and the settled cases are in example.rs.)

mod common;

use bracton::engine::{Cell, Model, Status, Suppose};
use bracton::lang::{self, LangError, Program};
use bracton::num::Num;
use bracton::proof::verify;
use bracton::values::{arith, money_in, Unit, Value};
use common::*;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

fn iso(text: &str) -> Value {
    Value::Date(bracton::date::Date::parse(text).unwrap())
}

/// What a cell comes to: nothing holds, it turns on these, or this value holds.
#[derive(Debug, PartialEq)]
enum Got {
    Nothing,
    Open(BTreeSet<String>),
    Value(String),
}

fn open(items: &[&str]) -> Got {
    Got::Open(items.iter().map(|i| i.to_string()).collect())
}

fn got(text: &str) -> Got {
    Got::Value(text.to_string())
}

fn winner_of(m: &Model, cell: &Cell) -> Option<Value> {
    m.winner(cell).map(|w| m.insts[w].value.clone().unwrap())
}

// ---------------------------------------------------------------- Exemption
// 207 < 213(a)(1) < 541.600(a) < 541.303(d) and the like.

const ALWAYS: [&str; 3] = ["teacher", "lawyer_or_doctor", "outside_sales"];

fn premium_in(events: &[&str], week: &str, answers: &[(&str, &str)]) -> Got {
    let f = Files::new();
    let mut text = format!("case c\nuse \"{}/cases/terms.brac\"\n\
                            event employs(acme, ana) on 2020-01-01 attested by acme\n\
                            event hours(acme, ana, {week}) = 50 on {week} attested by acme\n\
                            event agreed_rate(acme, ana) = $30 on 2020-01-01 attested by acme\n",
                           root().display());
    for e in events {
        text += &format!("event {} on 2020-01-01 attested by acme\n", e);
    }
    for (c, a) in answers {
        text += &format!("answer exempt_capacity(acme, ana, {}) is {} on 2020-01-01 by p for acme because \"x\"\n", c, a);
    }
    let path = f.write("l.brac", &text);
    let mut m = model_of(&path);
    let cell = match m.cell("premium", &[s("acme"), s("ana"), iso(week)]) {
        Some(c) if !c.holding.is_empty() => c,
        _ => return Got::Nothing,
    };
    match m.winner(&cell) {
        None => Got::Open(m.cell_issues(&cell).iter()
            .map(|i| if i.kind == "judgment" { i.args[2].to_string() } else { i.kind.to_string() }).collect()),
        Some(w) => {
            verify(&mut m, w).unwrap();
            Got::Value(m.insts[w].value.as_ref().unwrap().to_string())
        }
    }
}

fn premium(events: &[&str]) -> Got {
    premium_in(events, "2026-11-02", &[])
}

fn always_and(more: &[&str]) -> Got {
    open(&ALWAYS.iter().chain(more).copied().collect::<Vec<_>>())
}

fn open_set(g: Got) -> BTreeSet<String> {
    match g {
        Got::Open(set) => set,
        other => panic!("not open: {:?}", other),
    }
}

#[test]
fn exemption_by_the_hour_the_salary_test_closes_most() {
    deep(|| assert_eq!(premium(&[]), always_and(&[])))
}

#[test]
fn exemption_computer_employees_by_the_hour() {
    deep(|| {
        assert_eq!(premium(&["hourly_rate_of(acme, ana) = $27.63"]), always_and(&["computer_employee"]));
        assert_eq!(premium(&["hourly_rate_of(acme, ana) = $27.62"]), always_and(&[]));
    })
}

#[test]
fn exemption_on_salary_the_rest_open() {
    deep(|| {
        assert_eq!(premium(&["salary_basis(acme, ana) = $684"]),
                   always_and(&["executive", "administrative", "professional", "computer_employee"]));
        assert_eq!(premium(&["salary_basis(acme, ana) = $683.99"]), always_and(&[]));
    })
}

#[test]
fn exemption_highly_compensated() {
    deep(|| {
        let paid = ["salary_basis(acme, ana) = $2,100", "annual_compensation(acme, ana, 2026) = $107,432"];
        assert!(open_set(premium(&paid)).contains("highly_compensated"));
        let mut manual = paid.to_vec();
        manual.push("manual_worker(acme, ana)");
        assert!(!open_set(premium(&manual)).contains("highly_compensated"));
    })
}

#[test]
fn exemption_one_yes_is_enough() {
    deep(|| {
        assert_eq!(premium_in(&["salary_basis(acme, ana) = $900"], "2026-11-02", &[("executive", "yes")]), Got::Nothing);
    })
}

#[test]
fn exemption_a_yes_that_is_closed_does_not_count() {
    deep(|| {
        let mut closed = ALWAYS.to_vec();
        closed.sort();
        let mut answers = vec![("executive", "yes")];
        answers.extend(closed.iter().map(|c| (*c, "no")));
        assert_eq!(premium_in(&[], "2026-11-02", &answers), got("$150.00"));
    })
}

#[test]
fn exemption_no_claim_no_question() {
    deep(|| assert_eq!(premium(&["agreed_nonexempt(acme, ana)"]), got("$150.00")))
}

#[test]
fn exemption_another_exemption_is_a_gap() {
    deep(|| {
        assert_eq!(premium(&["agreed_nonexempt(acme, ana)", "other_exemption_claimed(acme, ana, motor_carrier)"]), open(&["gap"]));
    })
}

#[test]
fn exemption_before_2020_is_a_gap() {
    deep(|| {
        assert!(open_set(premium_in(&["salary_basis(acme, ana) = $500"], "2019-11-04", &[])).contains("gap"));
    })
}

// ---------------------------------------------------------------- Overtime

fn total_of(events: &[&str], hours: i64, pred: &str) -> Got {
    let f = Files::new();
    let mut text = format!("case c\nuse \"{}/cases/terms.brac\"\n\
                            event employs(firm, w) on 2026-01-01 attested by firm\n\
                            event agreed_nonexempt(firm, w) on 2026-01-01 attested by firm\n\
                            event hours(firm, w, 2026-11-02) = {hours} on 2026-11-08 attested by firm\n",
                           root().display());
    for e in events {
        text += &format!("event {} on 2026-11-08 attested by firm\n", e);
    }
    let mut m = model_of(&f.write("l.brac", &text));
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let args = if pred == "owes" { sym(&["firm", "w", "wages"]) } else { sym(&["firm", "w"]) };
    let args: Vec<Value> = args.into_iter().chain([day(2026, 11, 2)]).collect();
    let cell = m.cell(pred, &args).unwrap();
    match m.winner(&cell) {
        None => Got::Open(m.cell_issues(&cell).iter().map(|i| i.kind.to_string()).collect()),
        Some(w) => {
            verify(&mut m, w).unwrap();
            Got::Value(m.insts[w].value.as_ref().unwrap().to_string())
        }
    }
}

fn total(events: &[&str]) -> Got {
    total_of(events, 50, "owes")
}

#[test]
fn overtime_a_salary_pays_only_for_the_hours_it_is_for() {
    // 778.113(a), 778.315
    deep(|| {
        let salary = ["weekly_salary(firm, w) = $350", "salary_for(firm, w) = 35"];
        // $10 for each of the first 40, and $15 for the ten after
        assert_eq!(total(&salary), got("$550.00"));
        assert_eq!(total_of(&salary, 38, "owes"), got("$380.00"));
    })
}

#[test]
fn overtime_a_salary_for_more_than_forty() {
    deep(|| {
        // $500 for 50 hours: $10, and half that for ten; $15 for five more
        let salary = ["weekly_salary(firm, w) = $500", "salary_for(firm, w) = 50"];
        assert_eq!(total(&salary), got("$550.00"));
        assert_eq!(total_of(&salary, 55, "owes"), got("$625.00"));
    })
}

#[test]
fn overtime_monthly_salary() {
    // 778.113(b)
    deep(|| {
        assert_eq!(total_of(&["monthly_salary(firm, w) = $1,560", "salary_for(firm, w) = 40"], 50, "regular_rate"), got("$9.00"));
    })
}

#[test]
fn overtime_excluded_and_included() {
    // 207(e)
    deep(|| {
        let base = "agreed_rate(firm, w) = $10";
        for (kind, rate) in [("gift", got("$10.00")), ("commission", got("$12.00")), ("schedule_change_pay", got("$10.00")),
                             ("crypto", open(&["gap"]))] {
            let other = format!("other_pay(firm, w, 2026-11-02, x, {}) = $100", kind);
            assert_eq!(total_of(&[base, &other], 50, "regular_rate"), rate, "{}", kind);
        }
    })
}

#[test]
fn overtime_premiums() {
    // 207(e)(5)-(7), 207(h)
    deep(|| {
        let base = ["agreed_rate(firm, w) = $10", "premium_paid(firm, w, 2026-11-02, x) = $40"];
        for (reason, times, want) in [("excess_hours", "1.25", "$550.00"), ("special_day", "1.5", "$550.00"),
                                      ("special_day", "1.4", "$594.00"), ("night", "1.5", "$594.00")] {
            // in the rate: (500 + 40) / 50 = 10.80; 540 and ten half-hours at it
            let reason = format!("premium_for(firm, w, 2026-11-02, x) = {}", reason);
            let times = format!("premium_multiple(firm, w, 2026-11-02, x) = {}", times);
            assert_eq!(total(&[base[0], base[1], &reason, &times]), got(want), "{} {}", reason, times);
        }
    })
}

#[test]
fn overtime_floor() {
    // 206, 778.107
    deep(|| {
        // 50 hours at $5: topped up to $7.25, and half of $7.25 for ten
        assert_eq!(total(&["agreed_rate(firm, w) = $5"]), got("$398.75"));
    })
}

#[test]
fn overtime_retail_commissions() {
    // 207(i)
    deep(|| {
        let base = ["agreed_rate(firm, w) = $12", "retail_establishment(firm, w)"];
        assert_eq!(total(&[base[0], base[1], "commission_share(firm, w, 2026-11-02) = 51%"]), got("$600.00"));
        assert_eq!(total(&[base[0], base[1], "commission_share(firm, w, 2026-11-02) = 50%"]), got("$660.00"));
    })
}

// ---------------------------------------------------------------- Taxes

fn taxes(events: &[String]) -> Model {
    let f = Files::new();
    let root = root().display().to_string();
    let mut text = format!("case c\nuse \"{root}/cases/terms.brac\"\nuse \"{root}/rules/fica.brac\"\n\
                            event employs(firm, w) on 2026-01-01 attested by firm\n\
                            event agreed_nonexempt(firm, w) on 2026-01-01 attested by firm\n\
                            event agreed_rate(firm, w) = $1,000 on 2026-01-01 attested by firm\n");
    for e in events {
        text += &format!("event {} on 2026-11-08 attested by firm\n", e);
    }
    model_of(&f.write("l.brac", &text))
}

fn tax(m: &mut Model, tax: &str, week: &str) -> Option<String> {
    let cell = m.cell("employee_tax", &[s("firm"), s("w"), iso(week), s(tax)])?;
    winner_of(m, &cell).map(|v| v.to_string())
}

fn some(text: &str) -> Option<String> {
    Some(text.to_string())
}

#[test]
fn taxes_base_and_additional_medicare() {
    deep(|| {
        // 40 hours at $1,000 for five weeks: 200,000 after the fifth; the base of 184,500 in the fifth
        let weeks = ["2026-03-02", "2026-03-09", "2026-03-16", "2026-03-23", "2026-03-30", "2026-04-06"];
        let mut m = taxes(&weeks.iter().map(|w| format!("hours(firm, w, {}) = 40", w)).collect::<Vec<_>>());
        assert_eq!(tax(&mut m, "social_security", weeks[3]), some("$2,480.00"));
        assert_eq!(tax(&mut m, "social_security", weeks[4]), some("$1,519.00")); // on 24,500
        assert_eq!(tax(&mut m, "social_security", weeks[5]), None);
        assert_eq!(tax(&mut m, "additional_medicare", weeks[4]), None);
        assert_eq!(tax(&mut m, "additional_medicare", weeks[5]), some("$360.00"));
    })
}

#[test]
fn taxes_predecessor() {
    deep(|| {
        let mut m = taxes(&["hours(firm, w, 2026-03-02) = 40".into(), "predecessor_wages(firm, w, 2026) = $180,000".into()]);
        assert_eq!(tax(&mut m, "social_security", "2026-03-02"), some("$279.00")); // on 4,500
    })
}

#[test]
fn taxes_exclusions() {
    deep(|| {
        let week = "hours(firm, w, 2026-03-02) = 40".to_string();
        let mut m = taxes(&[week.clone(), "excluded_pay(firm, w, 2026-03-02, x, cafeteria_plan) = $1,000".into()]);
        assert_eq!(tax(&mut m, "medicare", "2026-03-02"), some("$565.50"));
        let mut m = taxes(&[week, "excluded_pay(firm, w, 2026-03-02, x, gold) = $1".into()]);
        assert_eq!(tax(&mut m, "medicare", "2026-03-02"), None);
    })
}

fn due(payweek: &str, hours: i64, lookback: i64) -> Vec<String> {
    let m = taxes(&[format!("hours(firm, w, {}) = {}", payweek, hours), format!("lookback_taxes(firm, 2026) = ${}", lookback)]);
    m.obligations().iter().filter(|(k, _)| k[2].to_string() == "employment_tax").map(|(k, _)| k[3].to_string()).collect()
}

#[test]
fn taxes_deposits() {
    // 26 CFR 31.6302-1; paid eleven days after the week starts
    deep(|| {
        assert_eq!(due("2026-10-05", 10, 50000), ["2026-11-16"]); // 15 November a Sunday
        assert_eq!(due("2026-10-05", 10, 50001), ["2026-10-21"]); // paid Friday the 16th
        assert_eq!(due("2026-10-26", 10, 50001), ["2026-11-12"]); // Veterans Day between
        assert_eq!(due("2026-03-02", 2000, 50000), ["2026-03-16"]); // over $100,000
    })
}

// ---------------------------------------------------------------- Engine

const BASE: &str = "
fact f(X) = V
    attested by X or :judge
judgment j(X) \"is it?\"
    answered by X
    open to :other
    settled by :judge
rule default
    p(X) = V
    when
        f(X) = V
rule exception
    overrides default
    p(X) = V + 1
    when
        f(X) = V
        judged j(X)
";

const EVENT: &str = "event f(a) = 1 on 2026-01-01 attested by a\n";

/// The model of the base rules with these events, and p(a) in it.
fn p(f: &Files, events: &str) -> (Model, Option<Cell>) {
    let mut m = f.model(BASE, events, None);
    let cell = m.cell("p", &sym(&["a"]));
    (m, cell)
}

fn p_winner(f: &Files, events: &str) -> Option<Value> {
    let (m, cell) = p(f, events);
    winner_of(&m, &cell.unwrap())
}

fn p_undecided(f: &Files, events: &str) -> (Model, bool) {
    let (m, cell) = p(f, events);
    let undecided = m.undecided(&cell.unwrap());
    (m, undecided)
}

#[test]
fn engine_undecided_then_either() {
    deep(|| {
        let f = Files::new();
        assert!(p_undecided(&f, EVENT).1);
        let yes = "answer j(a) is yes on 2026-01-02 by b for a because \"x\"\n";
        assert_eq!(p_winner(&f, &format!("{}{}", EVENT, yes)), Some(Value::int(2)));
        let no = "answer j(a) is no on 2026-01-02 by b for a because \"x\"\n";
        assert_eq!(p_winner(&f, &format!("{}{}", EVENT, no)), Some(Value::int(1)));
    })
}

#[test]
fn engine_settled_answer_prevails_even_if_earlier() {
    deep(|| {
        let text = format!("{}answer j(a) is yes on 2026-01-02 by b for judge because \"x\"\n\
                            answer j(a) is no on 2026-02-02 by b for a because \"x\"\n", EVENT);
        assert_eq!(p_winner(&Files::new(), &text), Some(Value::int(2)));
    })
}

#[test]
fn engine_answer_by_the_wrong_party_is_ignored() {
    deep(|| {
        let text = format!("{}answer j(a) is yes on 2026-01-02 by b for other because \"x\"\n", EVENT);
        let (m, undecided) = p_undecided(&Files::new(), &text);
        assert!(undecided);
        assert_eq!(m.warnings.len(), 1);
    })
}

#[test]
fn engine_challenge() {
    deep(|| {
        let f = Files::new();
        let text = format!("{}answer j(a) is no on 2026-01-02 by b for a because \"x\"\n", EVENT);
        let (m, _) = p(&f, &format!("{}challenge j(a) on 2026-01-03 by other because \"y\"\n", text));
        assert_eq!(m.contested.len(), 1);
        let (m, _) = p(&f, &format!("{}challenge j(a) on 2026-01-03 by stranger because \"y\"\n", text));
        assert_eq!((m.contested.len(), m.warnings.len()), (0, 1));
    })
}

#[test]
fn engine_undecided_readings_alike_are_read_once() {
    // Each layer has two rules that conclude alike from the layer below, which is undecided:
    // read for each of its instances, the layers would double, one upon another, without end.
    deep(|| {
        let mut rules = BASE.to_string();
        for k in 1..=40 {
            let below = if k == 1 { "p".to_string() } else { format!("l{}", k - 1) };
            for side in ["a", "b"] {
                rules += &format!("rule l{k}{side}\n    l{k}(X) = V\n    when\n        {below}(X) = V\n");
            }
        }
        let mut m = Files::new().model(&rules, EVENT, None);
        let cell = m.cell("l40", &sym(&["a"])).unwrap();
        assert!(m.undecided(&cell));
        // what it may be is all that p(a) may be: 1, or 2 if the exception applies
        let mut may: Vec<String> = cell.holding.iter().map(|i| m.insts[*i].value.as_ref().unwrap().to_string()).collect();
        may.sort();
        may.dedup();
        assert_eq!(may, ["1", "2"]);
        assert!(m.cell_issues(&cell).iter().any(|i| i.kind == "judgment"));
        assert!(m.insts.len() < 1000, "{} instances", m.insts.len());
    })
}

#[test]
fn engine_disputed_fact() {
    deep(|| {
        let (m, cell) = p(&Files::new(), &format!("{}event f(a) = 5 on 2026-01-01 attested by judge\n", EVENT));
        let cell = cell.unwrap();
        assert!(m.undecided(&cell));
        assert!(m.cell_issues(&cell).iter().any(|i| i.kind == "disputed"));
    })
}

#[test]
fn engine_incompetent_attestation() {
    deep(|| {
        let (m, cell) = p(&Files::new(), "event f(a) = 1 on 2026-01-01 attested by stranger\n");
        assert!(cell.is_none());
        assert!(m.warnings[0].to_string().contains("cannot attest"), "{:?}", m.warnings);
    })
}

#[test]
fn engine_priority_is_transitive_but_disapplying_reinstates() {
    deep(|| {
        let f = Files::new();
        let rules = "fact f(X) = V
    attested by X
fact g(X)
    attested by X
rule bottom
    p(X) = 1
    when
        f(X) = _
rule middle
    overrides bottom
    p(X) = 2
    when
        f(X) = _
rule top
    %s
    when
        g(X)
";
        let events = format!("{}event g(a) on 2026-01-01 attested by a\n", EVENT);
        let mut replaced = f.model(&rules.replace("%s", "overrides middle\n    p(X) = 3"), &events, None);
        assert_eq!(winner_value(&mut replaced, "p", &sym(&["a"])), Value::int(3));
        let mut disapplied = f.model(&rules.replace("%s", "disapplies middle for p(X)"), &events, None);
        assert_eq!(winner_value(&mut disapplied, "p", &sym(&["a"])), Value::int(1));
    })
}

#[test]
fn engine_conflict_is_reported_not_resolved() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(&format!("{}rule rival\n    p(X) = 9\n    when\n        f(X) = _\n", BASE),
                            &format!("{}answer j(a) is no on 2026-01-02 by b for a because \"x\"\n", EVENT), None);
        let cell = m.cell("p", &sym(&["a"])).unwrap();
        assert!(m.undecided(&cell));
        let kinds: BTreeSet<&str> = m.cell_issues(&cell).iter().map(|i| i.kind).collect();
        assert_eq!(kinds, BTreeSet::from(["conflict"]));
    })
}

#[test]
fn engine_division_by_zero_is_an_issue_not_a_crash() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model("fact f(X) = V\n    attested by X\n\
                             rule r\n    p(X) = 1 / V\n    when\n        f(X) = V\n",
                            "event f(a) = 0 on 2026-01-01 attested by a\n", None);
        let cell = m.cell("p", &sym(&["a"])).unwrap();
        let kinds: BTreeSet<&str> = m.cell_issues(&cell).iter().map(|i| i.kind).collect();
        assert_eq!(kinds, BTreeSet::from(["error"]));
    })
}

#[test]
fn engine_tampered_proof_fails() {
    deep(|| {
        let (mut m, cell) = p(&Files::new(), &format!("{}answer j(a) is yes on 2026-01-02 by b for a because \"x\"\n", EVENT));
        let w = m.winner(&cell.unwrap()).unwrap();
        verify(&mut m, w).unwrap();
        m.insts[w].value = Some(Value::int(3));
        assert!(verify(&mut m, w).is_err());
    })
}

#[test]
fn engine_proof_with_a_missing_exception_fails() {
    deep(|| {
        let (mut m, cell) = p(&Files::new(), &format!("{}answer j(a) is yes on 2026-01-02 by b for a because \"x\"\n", EVENT));
        let cell = cell.unwrap();
        let w = m.winner(&cell);
        let loser = *cell.instances.iter().find(|i| Some(**i) != w).unwrap();
        m.insts[loser].final_ = Some(Status::In);
        let e = verify(&mut m, loser).unwrap_err();
        assert!(e.0.contains("prevails"), "{}", e);
    })
}

#[test]
fn engine_proof_with_invented_fact_fails() {
    deep(|| {
        let (mut m, cell) = p(&Files::new(), &format!("{}answer j(a) is no on 2026-01-02 by b for a because \"x\"\n", EVENT));
        let w = m.winner(&cell.unwrap()).unwrap();
        Rc::make_mut(&mut m.program).events.clear();
        let e = verify(&mut m, w).unwrap_err();
        assert!(e.0.contains("no such event"), "{}", e);
    })
}

// ---------------------------------------------------------------- Refusals

const FACT: &str = "fact f(X) = V\n    attested by X\n";

#[test]
fn refusals() {
    deep(|| {
        let f = Files::new();
        let with = |more: &str| format!("{}{}", FACT, more);
        for (rules, saying) in [
            ("rule r\n    p(X)\n    when\n        g(X)\n".to_string(), "nothing declares"),
            (with("rule r\n    p(Y)\n    when\n        f(X) = _\n"), "Y has no value"),
            (with("rule r\n    f(X) = 1\n    when\n        f(X) = _\n"), "attested"),
            (with("rule r\n    overrides s\n    p(X)\n    when\n        f(X) = _\n"), "no rule law/s"),
            (with("rule r\n    p(X)\n    when\n        f(X) = _\n        not q(X)\n\
                   rule s\n    q(X)\n    when\n        f(X) = _\n        not p(X)\n"), "circular"),
            (with("rule r\n    overrides s\n    p(X)\n    when\n        f(X) = _\n\
                   rule s\n    overrides r\n    p(X)\n    when\n        f(X) = _\n"), "in a circle"),
            (with("rule r\n    owes(X, :b, :k, :d) = $1\n    when\n        f(X) = _\n"), "due date"),
        ] {
            f.refuses(&rules, saying);
        }
    })
}

/// A contract between a and b, under law with a firm rule and a waivable one.
fn contract(f: &Files, rules: &str) -> Result<Program, LangError> {
    f.write("rules.brac", &format!("public law\nuse \"{}/rules/settlement.brac\"\n{}\
                                    rule firm\n    p(X, :a) = 1\n    when\n        f(X) = _\n\
                                    rule soft\n    waivable\n    p(X, :b) = 1\n    when\n        f(X) = _\n",
                                   root().display(), FACT));
    let path: PathBuf = f.write("c.brac", &format!("contract deal between a, b\nuse \"rules.brac\"\n{}", rules));
    lang::load(&path, None)
}

#[test]
fn refusals_contract_cannot_bind_strangers() {
    deep(|| {
        let e = contract(&Files::new(), "rule r\n    owes(:c, :a, :rent, :x) = $5 due 2026-01-01\n").unwrap_err();
        matches(&e, "only speak of them");
    })
}

#[test]
fn refusals_contract_cannot_set_aside_mandatory_law() {
    deep(|| {
        let f = Files::new();
        matches(&contract(&f, "rule r\n    overrides law/firm\n    p(:a, :b) = 2\n").unwrap_err(), "cannot set aside");
        contract(&f, "rule r\n    overrides law/soft\n    p(:a, :b) = 2\n").unwrap();
    })
}

#[test]
fn refusals_unsigned_contract_binds_nobody() {
    deep(|| {
        let f = Files::new();
        contract(&f, "rule r\n    owes(:a, :b, :rent, :x) = $5 due 2026-01-01\n").unwrap();
        for (signers, count) in [(vec!["a"], 0), (vec!["a", "b"], 1)] {
            let events: String = signers.iter().map(|s| format!("event signed(deal, {s}) on 2026-01-01 attested by {s}\n")).collect();
            let path = f.write("l.brac", &format!("ledger l\nuse \"c.brac\"\n{}", events));
            assert_eq!(model_of(&path).obligations().len(), count, "{:?}", signers);
        }
    })
}

// ---------------------------------------------------------------- Values

#[test]
fn values_units() {
    deep(|| {
        assert_eq!(arith("*", &usd("30"), &Value::int(46)).unwrap(), usd("1380"));
        let yen = Unit::new("JPY", "Japanese yen", Some(0), "");
        for (op, a, b) in [("*", usd("1"), usd("1")), ("+", usd("1"), Value::int(1)),
                           ("+", usd("1"), money_in(Num::int(1), &yen))] {
            assert!(arith(op, &a, &b).is_err(), "{} {} {}", a, op, b);
        }
    })
}

// ---------------------------------------------------------------- Soundness
// What the engine calls decided must come out the same however open questions are answered.
// Random programs, every combination of answers.

/// A small generator of its own (SplitMix64), seeded so that every run tries the same programs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    /// From a to b, both included.
    fn randint(&mut self, a: i64, b: i64) -> i64 {
        a + (self.next() % (b - a + 1) as u64) as i64
    }

    fn random(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn choice<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.randint(0, items.len() as i64 - 1) as usize]
    }
}

fn random_program(rng: &mut Rng) -> (String, String) {
    let mut text: String = (0..2).map(|i| format!("fact f{i}(X) = V\n    attested by X\n")).collect();
    text += &(0..3).map(|i| format!("judgment j{i}(X) \"j{i}?\"\n    answered by X\n    open to X\n    settled by :judge\n"))
        .collect::<String>();
    let mut preds: Vec<String> = vec![];
    for n in 0..4 {
        let mut labels: Vec<String> = vec![];
        for k in 0..rng.randint(1, 4) {
            let mut body = vec![format!("f{}(X) = _V", rng.randint(0, 1))];
            for _ in 0..rng.randint(0, 3) {
                let kind = rng.choice(&["judged", "not", "where", "atom", "sum", "cmp"]);
                let some = !preds.is_empty();
                let pred = |rng: &mut Rng| preds[rng.randint(0, preds.len() as i64 - 1) as usize].clone();
                if kind == "judged" {
                    let not = rng.choice(&["", "not "]);
                    body.push(format!("judged {}j{}(X)", not, rng.randint(0, 2)));
                } else if some && kind == "not" {
                    let p = pred(rng);
                    body.push(format!("not {}(X) = {}", p, rng.choice(&["_", "1", "2"])));
                } else if some && kind == "where" {
                    let p = pred(rng);
                    let op = rng.choice(&["<", ">", "="]);
                    let than = rng.choice(&["1", "_V"]);
                    let and = rng.choice(&["", " and _Y != X", " and _Y = X"]);
                    body.push(format!("not {}(_Y) = W where W {} {}{}", p, op, than, and));
                } else if some && kind == "atom" {
                    let p = pred(rng);
                    body.push(format!("{}(X) = _U{}", p, body.len()));
                    if rng.random() < 0.5 {
                        body.push(format!("_U{} > {}", body.len() - 1, rng.randint(0, 3)));
                    }
                } else if some && kind == "sum" {
                    let p = pred(rng);
                    body.push(format!("S{} = sum of {}(_)", body.len(), p));
                    body.push(format!("S{} < {}", body.len() - 1, rng.randint(0, 4)));
                } else if kind == "cmp" {
                    body.push(format!("_V < {}", rng.randint(0, 3)));
                }
            }
            let mut values: Vec<String> = vec!["1".into(), "2".into(), "_V".into()];
            values.extend(body.iter().filter(|b| b.contains("= _U")).map(|b| b.split("= ").nth(1).unwrap().to_string()));
            values.extend(body.iter().filter(|b| b.contains("sum of")).map(|b| b.split(" =").next().unwrap().to_string()));
            let label = format!("r{}{}", n, k);
            let targets: Vec<String> = labels.iter().filter(|_| rng.random() < 0.5).cloned().collect();
            text += &format!("rule {}\n", label);
            if !targets.is_empty() && rng.random() < 0.4 {
                text += &targets.iter().map(|t| format!("    disapplies {} for p{}(X)\n", t, n)).collect::<String>();
            } else {
                text += &targets.iter().map(|t| format!("    overrides {}\n", t)).collect::<String>();
                let refs: Vec<&str> = values.iter().map(|v| v.as_str()).collect();
                text += &format!("    p{}(X) = {}\n", n, rng.choice(&refs));
            }
            text += &format!("    when\n        {}\n", body.join("\n        "));
            labels.push(label);
        }
        preds.push(format!("p{}", n));
    }
    let mut events = String::new();
    for i in 0..2 {
        for x in ["a", "b"] {
            if rng.random() < 0.8 {
                events += &format!("event f{}({}) = {} on 2026-01-01 attested by {}\n", i, x, rng.randint(0, 3), x);
            }
        }
    }
    (text, events)
}

/// Every combination of yes and no for these judgments.
fn every_answer(keys: &[(Rc<str>, Vec<Value>)]) -> Vec<Suppose> {
    (0..1u32 << keys.len()).map(|bits| {
        // as itertools.product((True, False), ...): the first key changes slowest, yes first
        keys.iter().enumerate()
            .map(|(i, k)| (k.clone(), Value::Bool((bits >> (keys.len() - 1 - i)) & 1 == 0))).collect()
    }).collect()
}

#[test]
fn soundness_decided_means_decided() {
    deep(|| {
        let f = Files::new();
        let mut rng = Rng(20261201);
        let (mut decided, mut undecided) = (0, 0);
        for _ in 0..250 {
            let (rules, events) = random_program(&mut rng);
            let program = || format!("{}{}", rules, events);
            let mut m = f.model(&rules, &events, None);
            let keys: Vec<(Rc<str>, Vec<Value>)> = (0..3).flat_map(|i| ["a", "b"].map(|x| (format!("j{}", i).into(), sym(&[x]))))
                .collect();
            let mut worlds: Vec<Model> = every_answer(&keys).into_iter()
                .map(|suppose| Model::new(m.program.clone(), None, suppose)).collect();
            for pred in ["p0", "p1", "p2", "p3"] {
                for x in ["a", "b"] {
                    let args = sym(&[x]);
                    let cell = m.cell(pred, &args);
                    if let Some(c) = &cell {
                        if m.undecided(c) {
                            undecided += 1;
                            assert!(!m.cell_issues(c).is_empty(), "{}", program());
                            continue;
                        }
                    }
                    decided += 1;
                    let won = cell.as_ref().and_then(|c| m.winner(c));
                    let here = won.map(|w| m.insts[w].value.clone().unwrap());
                    if let Some(w) = won {
                        verify(&mut m, w).unwrap_or_else(|e| panic!("{}\n{}", e, program()));
                    }
                    for w in worlds.iter_mut() {
                        let c = w.cell(pred, &args);
                        let there = c.as_ref().and_then(|c| winner_of(w, c));
                        assert!(!(c.as_ref().map(|c| w.undecided(c)).unwrap_or(false) && here.is_some()), "{}", program());
                        assert_eq!(here, there, "{}", program());
                    }
                }
            }
        }
        assert!(decided > 300, "{} decided", decided);
        assert!(undecided > 300, "{} undecided", undecided);
    })
}

#[test]
fn soundness_named_issues_are_enough() {
    deep(|| {
        // Answering just the judgments named, either way, leaves no judgment named that was not.
        let f = Files::new();
        let mut rng = Rng(7);
        for _ in 0..150 {
            let (rules, events) = random_program(&mut rng);
            let m = f.model(&rules, &events, None);
            for pred in ["p2", "p3"] {
                let cells: Vec<(Vec<Value>, Cell)> = m.cells(pred).map(|t| t.iter().map(|(k, c)| (k.to_vec(), c.clone())).collect())
                    .unwrap_or_default();
                for (args, cell) in cells {
                    let named: Vec<(Rc<str>, Vec<Value>)> = m.cell_issues(&cell).iter().filter(|i| i.kind == "judgment")
                        .map(|i| (i.pred.clone(), i.args.clone())).collect();
                    for suppose in every_answer(&named) {
                        let mut w = Model::new(m.program.clone(), None, suppose);
                        let left: BTreeSet<&str> = match w.cell(pred, &args) {
                            Some(c) if w.undecided(&c) => w.cell_issues(&c).iter().map(|i| i.kind).collect(),
                            _ => BTreeSet::new(),
                        };
                        assert!(!left.contains("judgment"), "{}{}", rules, events);
                    }
                }
            }
        }
    })
}
