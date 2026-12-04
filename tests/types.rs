//! Types on declarations, and what they refuse.

mod common;

use bracton::lang::{self, Program, Tokens};
use bracton::types::parse_type;
use bracton::where_::Where;
use common::*;
use std::rc::Rc;

const HOURS: &str = "fact hours(Employer: party, Worker: party, Week: date) = H: number\n    attested by Employer\n";

/// Refused, saying so; or, saying nothing, not refused.
fn refuses(f: &Files, rules: &str, saying: &str) {
    if saying.is_empty() {
        f.model(rules, "", None);
    } else {
        f.refuses(rules, saying);
    }
}

/// Rules and events that are refused when loaded, with an error matching the pattern.
fn refused(f: &Files, rules: &str, events: &str, saying: &str) {
    match f.program(rules, events) {
        Ok(_) => panic!("not refused, expected {:?}", saying),
        Err(e) => assert!(regex::Regex::new(saying).unwrap().is_match(&e.to_string()),
                          "{:?} does not say {:?}", e.to_string(), saying),
    }
}

fn program(f: &Files, rules: &str, events: &str) -> Rc<Program> {
    f.model(rules, events, None).program.clone()
}

fn shown(types: &[Option<bracton::types::Type>]) -> Vec<Option<String>> {
    types.iter().map(|t| t.as_ref().map(|t| t.to_string())).collect()
}

#[test]
fn an_event_that_does_not_fit() {
    deep(|| {
        let f = Files::new();
        refuses(&f, HOURS, ""); // declaring is fine
        refused(&f, HOURS, "event hours(acme, ana, 2026-11-02) = $46 on 2026-11-08 attested by acme\n",
                r"hours: H is a number, not \$46.00");
        refused(&f, HOURS, "event hours(acme, ana, monday) = 46 on 2026-11-08 attested by acme\n",
                "Week is a date, not monday");
    })
}

#[test]
fn one_of() {
    deep(|| {
        let f = Files::new();
        let rules = "fact w4(E: party, W: party) = Status: one of (:single, :joint, :head)\n    attested by W\n";
        f.model(rules, "event w4(acme, ana) = joint on 2026-01-01 attested by ana\n", None);
        refused(&f, rules, "event w4(acme, ana) = married on 2026-01-01 attested by ana\n",
                "Status is one of single, joint, head, not married");
        // a rule that tests for a choice that cannot be made could never apply
        refuses(&f, &format!("{}rule 1\n    p(E)\n    when\n        w4(E, _) = :maried\n", rules), "not maried");
    })
}

#[test]
fn values_written_in_rules() {
    deep(|| {
        let f = Files::new();
        refuses(&f, &format!("{}rule 1\n    p(E)\n    when\n        hours(E, _, :monday) = _\n", HOURS), "Week is a date");
        refuses(&f, "term rate(A: party, B: party) = Price: USD\nrule 1\n    rate(:a, :b) = 5\n",
                r"Price is an amount in USD, not 5");
    })
}

#[test]
fn a_value_a_rule_computes() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model("fact n(A) = N\n    attested by A\nterm rate(A: party) = Price: USD\n\
                             rule 1\n    rate(A) = N\n    when\n        n(A) = N\n",
                            "event n(a) = 5 on 2026-01-01 attested by a\n", None);
        let cell = m.cell("rate", &sym(&["a"])).unwrap();
        assert!(m.undecided(&cell));
        let issues = m.cell_issues(&cell);
        assert!(issues.iter().next().unwrap().text.contains("Price is an amount in USD, not 5"));
    })
}

#[test]
fn who_attests_is_a_party() {
    deep(|| {
        let p = program(&Files::new(), "fact f(X, Y: date)\n    attested by X\n", "");
        assert_eq!(shown(&p.facts["f"].types), [Some("party".to_string()), Some("date".to_string())]);
    })
}

#[test]
fn answers_fit_the_judgment() {
    deep(|| {
        let rules = "judgment j(A: party, Day: date) \"ok?\"\n    answered by A\n    open to :b\n    settled by :court\n";
        refused(&Files::new(), rules, "answer j(a, soon) is yes on 2026-01-01 by a for a because \"x\"\n",
                "Day is a date, not soon");
    })
}

#[test]
fn writing_types() {
    deep(|| {
        let f = Files::new();
        let p = program(&f, "unit hour \"an hour\"\n\
                             fact f(A:party, B: USD/hour,\n    C: amount) = D: yes_or_no\n\
                             \x20   \"wrapped, with its gloss below\"\n    attested by A\n", "");
        let decl = &p.facts["f"];
        let mut all: Vec<String> = decl.types.iter().map(|t| t.as_ref().unwrap().to_string()).collect();
        all.push(decl.value_type.as_ref().unwrap().to_string());
        assert_eq!(all, ["party", "USD/hour", "amount", "yes_or_no"]);
        assert_eq!(decl.gloss, "wrapped, with its gloss below");
        refuses(&f, "fact f(A: thing)\n    attested by A\n", "thing is not a type");
        refuses(&f, "fact f(A, A)\n    attested by A\n", "names an argument twice");
    })
}

#[test]
fn words_for_choices_and_arguments() {
    deep(|| {
        // what a choice means, and what an argument is, said for whoever is asked; neither changes
        // what the type admits
        let f = Files::new();
        let p = program(&f, "types Payer: symbol \"who paid it, such as acme\"\n\
                             fact paid(P: party, Payer, Year: number \"the year it was paid in\") = Kind: one of (\n\
                             \x20       :wages \"wages or salary\", :tips)\n\
                             \x20   \"a payment of a kind\"\n    attested by P\n",
                        "event paid(ana, acme, 2026) = wages on 2026-01-01 attested by ana\n");
        let decl = &p.facts["paid"];
        let notes: Vec<&str> = decl.types.iter().map(|t| t.as_ref().unwrap().note.as_str()).collect();
        assert_eq!(notes, ["", "who paid it, such as acme", "the year it was paid in"]);
        let kind = decl.value_type.as_ref().unwrap();
        assert_eq!((kind.label("wages"), kind.label("tips")), ("wages or salary".to_string(), "tips".to_string()));
        // the words aside, the same type
        let mut tokens = Tokens::new("one of (:wages, :tips)", &Where::words("t"), false).unwrap();
        assert_eq!(*kind, parse_type(&mut tokens, &indexmap::IndexMap::new()).unwrap());
        assert_eq!(decl.gloss, "a payment of a kind"); // words after the value's type are its gloss
        refuses(&f, "fact f(A: party) = K: one of (:a, :b, :a)\n    attested by A\n", "a choice is named twice");
    })
}

#[test]
fn how_a_fact_is_asked() {
    deep(|| {
        let f = Files::new();
        let p = program(&f, "fact paid(P: party, Year: number) = Amount: USD \"paid in the year\"\n\
                             \x20   asks \"What did {P} pay in {Year}?\"\n    attested by P\n\
                             stub part(P: party) = Amount: USD \"a part\"\n    asks \"How much of it is {P}'s?\"\n", "");
        assert_eq!(p.facts["paid"].asks, "What did {P} pay in {Year}?");
        assert_eq!(p.terms["part"].asks, "How much of it is {P}'s?");
        refuses(&f, "fact f(A: party)\n    asks \"Did {B}?\"\n    attested by A\n", "f has no argument B to ask with");
        // and what answering none means, where it means something
        let p = program(&f, "fact ends(P: party, Year: number) = Day: date \"the last day, if not December 31\"\n\
                             \x20   asks \"When did {P's} {Year} end?\" or \"December 31, {Year}\"\n    attested by P\n", "");
        assert_eq!(p.facts["ends"].asks_none, "December 31, {Year}");
        refuses(&f, "fact f(A: party)\n    asks \"Did {A}?\" or \"No, {B's}\"\n    attested by A\n", "f has no argument B to ask with");
    })
}

#[test]
fn the_rules_are_typed() {
    deep(|| {
        let program = lang::load(&root().join("examples").join("ana").join("november.brac"), None).unwrap();
        let mut untyped = vec![];
        for (p, d) in &program.facts {
            for (a, t) in d.atom.args.iter().zip(&d.types) {
                if t.is_none() {
                    untyped.push(format!("{}.{}", p, a.var_name().unwrap()));
                }
            }
        }
        assert_eq!(untyped, ["paid.Period", "released.Period"]);
    })
}
