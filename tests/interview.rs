//! The interview: the questions that stand between a goal and its answer, asked down the rules.

mod common;

use bracton::engine::{Model, Suppose};
use bracton::interview::{wording, Interview, Question};
use bracton::values::Value;
use common::*;
use std::rc::Rc;

const LAW: &str = r#"public law "a small tax"

fact income(Person: party) = Amount: USD "income for the year"
    attested by Person
fact exempt(Person: party) "exempt from the tax"
    attested by Person
fact relief(Person: party, Kind: symbol) = Amount: USD "relief of a kind"
    attested by Person
fact rate_set(Year: number) = Rate: number "the rate the authority set"
    attested by :authority

rule 1 "ten percent of income"
    tax(P) = Income * 10%
    when
        income(P) = Income
        not exempt(P)

rule 2 "less relief, where there is income over $1,000"
    overrides 1
    tax(P) = max($0, Income * 10% - Relief)
    when
        income(P) = Income
        Income > $1,000
        not exempt(P)
        relief(P, _) = Relief
"#;

fn ana() -> Option<Value> {
    Some(Value::sym("ana"))
}

fn s(name: &str) -> Option<Value> {
    Some(Value::sym(name))
}

fn question(pred: &str, pattern: Vec<Option<Value>>) -> Question {
    Question { pred: pred.into(), pattern, more: false }
}

fn more(pred: &str, pattern: Vec<Option<Value>>) -> Question {
    Question { pred: pred.into(), pattern, more: true }
}

fn denial(pred: &str, pattern: Vec<Option<Value>>) -> (Rc<str>, Vec<Option<Value>>) {
    (pred.into(), pattern)
}

/// The model of a ledger of these events under the law, and the questions for goal(ana).
fn questions(files: &Files, law: &str, events: &[&str], denied: Vec<(Rc<str>, Vec<Option<Value>>)>, goal: &str)
    -> (Model, Vec<Question>) {
    files.write("law.brac", law);
    let text = format!("ledger books\nuse \"law.brac\"\n{}",
                       events.iter().map(|e| format!("event {} on 2026-04-15 attested by ana\n", e)).collect::<String>());
    let mut model = Model::new(load(&files.write("books.brac", &text)), None, Suppose::new());
    let asked = Interview::new(&mut model, denied).questions(goal, &[ana()]);
    (model, asked)
}

// ---- Asking

fn asking(events: &[&str], denied: Vec<(Rc<str>, Vec<Option<Value>>)>) -> (Model, Vec<Question>) {
    questions(&Files::new(), LAW, events, denied, "tax")
}

#[test]
fn the_first_premise_first() {
    deep(|| {
        let (_, asked) = asking(&[], vec![]);
        assert_eq!(asked, [question("income", vec![ana()])]);
    })
}

#[test]
fn a_failed_test_ends_the_rule() {
    deep(|| {
        let (_, asked) = asking(&["income(ana) = $500"], vec![]);
        assert_eq!(asked, [question("exempt", vec![ana()])]); // rule 2 needs over $1,000
    })
}

#[test]
fn an_argument_the_rules_leave_open_is_left_to_the_answer() {
    deep(|| {
        let (_, asked) = asking(&["income(ana) = $5,000"], vec![denial("exempt", vec![ana()])]);
        assert_eq!(asked, [question("relief", vec![ana(), None])]);
    })
}

#[test]
fn none_left_and_decided() {
    deep(|| {
        let (mut model, asked) = asking(&["income(ana) = $5,000", "relief(ana, housing) = $100"],
                                        vec![denial("exempt", vec![ana()])]);
        assert_eq!(asked, []); // rule 2 takes one relief, not every one: no more is asked for
        assert_eq!(winner_value(&mut model, "tax", &sym(&["ana"])).to_string(), "$400.00");
    })
}

#[test]
fn yes_ends_what_rests_on_no() {
    deep(|| {
        let (_, asked) = asking(&["income(ana) = $5,000", "exempt(ana)"], vec![]);
        assert_eq!(asked, []);
    })
}

#[test]
fn what_an_authority_attests_is_not_asked() {
    deep(|| {
        let (mut model, _) = asking(&[], vec![]);
        assert!(!Interview::new(&mut model, vec![]).asked_of_person("rate_set"));
    })
}

// ---- Asking for more

const SUMMED: &str = r#"public law "a tax on every payment"

types Payer: symbol "who paid it"
fact paid(Person: party, Payer) = Amount: USD "a payment"
    asks "Was {Person} paid by {Payer}?"
    attested by Person
fact withheld(Person: party, Payer) = Amount: USD "what the payer withheld"
    attested by Person

rule 1 "ten percent of every payment, less what was withheld from it"
    tax(P) = Due
    when
        paid(P, _) = _
        Due = sum of owed(P, _)

rule 2 "on each payment"
    owed(P, S) = Amount * 10% - Withheld
    when
        paid(P, S) = Amount
        withheld(P, S) = Withheld

fact home(Person: party, Home: symbol) "a home the person keeps"
    attested by Person
fact approved(Person: party, Payer) "the payment was approved"
    attested by Person

rule 3 "ten dollars for each kind of credit"
    credits(P) = $10 * N
    when
        paid(P, _) = _
        N = count of credit(P, _)

rule 4 "a credit for keeping a home: one is enough"
    credit(P, :home)
    when
        home(P, _)

rule 5 "every approved payment, where there is one"
    approved_total(P) = Total
    when
        approved_paid(P, _) = _
        Total = sum of approved_paid(P, _)

rule 6 "a payment, approved"
    approved_paid(P, S) = Amount
    when
        paid(P, S) = Amount
        approved(P, S)
"#;

fn asking_for_more(events: &[&str], denied: Vec<(Rc<str>, Vec<Option<Value>>)>, goal: &str) -> (Model, Vec<Question>) {
    questions(&Files::new(), SUMMED, events, denied, goal)
}

#[test]
fn what_a_sum_is_taken_of_is_asked_until_there_is_no_more() {
    deep(|| {
        let (_, asked) = asking_for_more(&[], vec![], "tax");
        assert_eq!(asked, [question("paid", vec![ana(), None])]);
        // one payer is not all of them: are there more? and, meanwhile, what turns on the one
        let (_, asked) = asking_for_more(&["paid(ana, acme) = $1,000"], vec![], "tax");
        assert_eq!(asked, [more("paid", vec![ana(), None]), question("withheld", vec![ana(), s("acme")])]);
        let (mut model, asked) = asking_for_more(
            &["paid(ana, acme) = $1,000", "paid(ana, bolt) = $500", "withheld(ana, acme) = $40", "withheld(ana, bolt) = $10"],
            vec![denial("paid", vec![ana(), None])], "tax");
        assert_eq!(asked, []);
        assert_eq!(winner_value(&mut model, "tax", &sym(&["ana"])).to_string(), "$100.00");
    })
}

#[test]
fn only_what_is_counted() {
    deep(|| {
        // the credits are counted, but a home is not what is counted: one is enough, and no more is asked
        let (_, asked) = asking_for_more(&["paid(ana, acme) = $1,000"], vec![], "credits");
        assert_eq!(asked, [question("home", vec![ana(), None])]);
        let (_, asked) = asking_for_more(&["paid(ana, acme) = $1,000", "home(ana, flat)"], vec![], "credits");
        assert_eq!(asked, []);
    })
}

#[test]
fn what_a_sum_rests_on_is_asked_for_though_none_holds_yet() {
    deep(|| {
        // acme's payment was not approved, so nothing is summed yet; there may still be another payer
        let (_, asked) = asking_for_more(&["paid(ana, acme) = $1,000"],
                                         vec![denial("approved", vec![ana(), s("acme")])], "approved_total");
        assert_eq!(asked, [more("paid", vec![ana(), None])]);
    })
}

#[test]
fn the_question_in_words() {
    deep(|| {
        let (model, _) = asking_for_more(&[], vec![], "tax");
        assert_eq!(wording(&model.program, "paid", &[ana(), None]), "Was ana paid by who paid it?");
        assert_eq!(wording(&model.program, "paid", &[ana(), s("acme_corp")]), "Was ana paid by acme corp?");
        assert_eq!(wording(&model.program, "withheld", &[ana(), None]), "what the payer withheld");
    })
}
