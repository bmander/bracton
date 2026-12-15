//! Rules that ask how another rule would come out with a different set of premises.

mod common;

use bracton::engine::{Ground, Model};
use bracton::interview::Interview;
use bracton::proof::{facts_in, render, verify, Of};
use bracton::values::Value;
use common::*;
use std::rc::Rc;

fn checked(m: &mut Model, pred: &str, args: &[Value], expected: Value) -> usize {
    let cell = m.cell(pred, args).unwrap_or_else(|| panic!("no {pred}"));
    let id = m.winner(&cell).unwrap_or_else(|| panic!("undecided {pred}"));
    assert_eq!(m.insts[id].value, Some(expected));
    verify(m, id).unwrap();
    id
}

const TAX: &str = r#"
fact gross(X) = V: number
    attested by X
term deduction(X) = V otherwise 0
rule ordinary
    deduction(X) = 1
    when
        gross(X)
rule special(1)
    overrides ordinary
    deduction(X) = 5
    when
        gross(X)
        net(X) = Base without "special(1)"
        Base <= 10
rule net
    net(X) = G - D
    when
        gross(X) = G
        deduction(X) = D
rule before
    before(X) = Base
    when
        net(X) = Base without deduction
"#;

const BOOKS: &str = "event gross(a) = 11 on 2025-01-01 attested by a\n\
                     event gross(b) = 12 on 2026-01-01 attested by b\n";

#[test]
fn exclusion_breaks_only_the_path_through_the_suspended_rule() {
    let f = Files::new();
    let mut m = f.model(TAX, BOOKS, None);
    let id = checked(&mut m, "net", &[s("a")], int(6));
    let lines = render(&mut m, Of::Inst(id)).join("\n");
    assert!(lines.contains("without \"law/special(1)\""), "{lines}");
    assert!(lines.contains("net(a) = 10"), "{lines}");
    checked(&mut m, "net", &[s("b")], int(11));
    let before = checked(&mut m, "before", &[s("a")], int(11));
    let lines = render(&mut m, Of::Inst(before)).join("\n");
    assert!(lines.contains("without deduction"), "{lines}");
    assert!(lines.contains("deduction(a) = 0"), "{lines}");
    assert_eq!(facts_in(&m, before).len(), 1);
    f.refuses(&TAX.replace("without \"special(1)\"", "without \"ordinary\""), "circular definition");
    f.refuses(&TAX.replace("without \"special(1)\"", "assuming gross(X) = 0"), "circular definition");
}

#[test]
fn hypothetical_keys_are_local_and_proof_carries_the_binding() {
    let f = Files::new();
    let rules = r#"
fact gross(X) = V: number
    attested by X
rule sum-all
    total() = sum of gross(_)
rule changed
    changed(X) = New
    when
        gross(X) = G
        total() = New assuming gross(X) = G * 2
rule together
    together() = N
    when
        total() = N assuming gross(:a) = 3 assuming gross(:b) = 4
"#;
    let mut m = f.model(rules, BOOKS, None);
    checked(&mut m, "total", &[], int(23));
    let id = checked(&mut m, "changed", &[s("a")], int(34));
    checked(&mut m, "changed", &[s("b")], int(35));
    checked(&mut m, "together", &[], int(7));
    let lines = render(&mut m, Of::Inst(id)).join("\n");
    assert!(lines.contains("assuming gross(a) = 22"), "{lines}");
    assert!(lines.contains("gross(a) = 22    [assumed in this scope]"), "{lines}");
    assert!(lines.contains("gross(b) = 12"), "{lines}");
    let Ground::Scoped { context, .. } = &mut m.insts[id].premises[1] else { panic!() };
    Rc::make_mut(context).changes.assuming[0].1 = int(11);
    assert!(verify(&mut m, id).unwrap_err().to_string().contains("wrong scope"));

    let mut past = f.model(rules, BOOKS, Some(date(2025, 6, 1)));
    checked(&mut past, "changed", &[s("a")], int(22));
    assert_eq!(value(&mut past, "changed", &[s("b")]), Holds::Nothing);
}

#[test]
fn nested_scopes_inherit_changes_and_restore_the_outer_model() {
    let f = Files::new();
    let rules = r#"
fact gross(X) = V
    attested by X
term factor(X) = N
rule times
    factor(X) = 2
    when
        gross(X)
rule times-gross
    scaled(X) = G * F
    when
        gross(X) = G
        factor(X) = F
rule inner
    inner(X) = N
    when
        scaled(X) = N assuming factor(X) = 3
term outer(X) = N
rule outer
    outer(X) = N
    when
        inner(X) = N assuming gross(X) = 100
"#;
    let mut m = f.model(rules, BOOKS, None);
    let id = checked(&mut m, "outer", &[s("a")], int(300));
    checked(&mut m, "inner", &[s("a")], int(33));
    checked(&mut m, "scaled", &[s("a")], int(22));
    let Ground::Scoped { premises, .. } = &mut m.insts[id].premises[0] else { panic!() };
    premises[0] = Ground::Read(usize::MAX);
    assert!(verify(&mut m, id).is_err());
}

#[test]
fn interview_asks_for_the_remaining_actual_fact() {
    let f = Files::new();
    let rules = r#"
fact paid(X) = V
    attested by X
fact rate(X) = V
    attested by X
rule due
    amount(X) = P * R
    when
        paid(X) = P
        rate(X) = R
term simple(X) = N
rule simple
    simple(X) = A
    when
        amount(X) = A assuming rate(X) = 2
"#;
    let mut m = f.model(rules, "", None);
    let questions = Interview::new(&mut m, vec![]).questions("simple", &[Some(s("a"))]);
    assert_eq!(questions.len(), 1);
    assert_eq!(&*questions[0].pred, "paid");
}

#[test]
fn rejects_unknown_suspensions_and_bad_bindings() {
    let f = Files::new();
    for (change, message) in [
        ("without absent", "nothing declares"),
        ("without \"absent\"", "no rule named"),
        ("assuming absent(X) = 1", "nothing declares"),
        ("assuming gross(X, X) = 1", "takes 1 argument"),
        ("assuming gross(_) = 1", "concrete key"),
        ("assuming gross(X) = NotBound", "has no value"),
        ("assuming gross(X) = $5", "number"),
    ] {
        f.refuses(&TAX.replace("without deduction", change), message);
    }
}

#[test]
fn scoped_judgments_and_absences_do_not_change_the_record() {
    let f = Files::new();
    let rules = r#"
fact enrolled(X)
    attested by X
fact elected(X)
    attested by X
judgment eligible(X) "eligible?"
    answered by X
    open to :other
    settled by :judge
rule credit
    credit(X)
    when
        enrolled(X)
        not elected(X)
        judged eligible(X)
rule possible
    possible(X)
    when
        credit(X) without elected
rule allowed
    allowed(X)
    when
        enrolled(X)
        credit(X) assuming elected(X) = no assuming eligible(X)
"#;
    let events = "event enrolled(a) on 2025-01-01 attested by a\n\
                  event elected(a) on 2025-01-01 attested by a\n";
    let mut m = f.model(rules, events, None);
    assert_eq!(value(&mut m, "credit", &[s("a")]), Holds::Nothing);
    assert_eq!(value(&mut m, "possible", &[s("a")]), Holds::Undecided);
    let id = checked(&mut m, "allowed", &[s("a")], Value::Bool(true));
    assert_eq!(m.answer_to("eligible", &[s("a")]), (None, None));
    assert!(bracton::proof::decisions_in(&mut m, id).is_empty());
    let lines = render(&mut m, Of::Inst(id)).join("\n");
    assert!(lines.contains("supposed yes"), "{lines}");
}

#[test]
fn audit_checks_the_scoped_rule_against_the_source() {
    let f = Files::new();
    let mut m = f.model(TAX, BOOKS, None);
    let id = checked(&mut m, "before", &[s("a")], int(11));
    let program = Rc::make_mut(&mut m.program);
    let net = program.rules.iter_mut().find(|r| &*r.key.pred == "net").unwrap();
    net.head.as_mut().unwrap().value = bracton::lang::Expr::Lit(int(3));
    assert!(verify(&mut m, id).unwrap_err().to_string().contains("does not follow"));
}

#[test]
fn assumptions_read_the_outer_world_and_recheck_contradictions() {
    let f = Files::new();
    let rules = r#"
fact gross(X) = V: number
    attested by X
fact exempt(X)
    attested by X
contradiction too-much
    when
        gross(X) = G
        G > 15
        exempt(X)
rule double
    doubled(X) = D
    when
        gross(X)
        gross(X) = D assuming gross(X) = gross(X) * 2
"#;
    let mut m = f.model(rules, &format!("{BOOKS}event exempt(a) on 2025-01-01 attested by a\n"), None);
    assert_eq!(value(&mut m, "doubled", &[s("a")]), Holds::Undecided);
    assert!(m.violations.is_empty());
    checked(&mut m, "gross", &[s("a")], int(11));
    checked(&mut m, "doubled", &[s("b")], int(24));
}
