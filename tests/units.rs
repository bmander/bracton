//! Units: currencies, scrip, points and hours, and what may pay what.

mod common;

use bracton::engine::{Cell, Model};
use bracton::num::Num;
use bracton::values::{arith, call, money, money_in, Unit, Value};
use common::*;
use std::collections::BTreeMap;

fn currencies() -> String {
    format!("use \"{}/rules/currencies.brac\"\n", root().display())
}

fn int(n: i64) -> Num {
    Num::int(n)
}

fn ratio(n: i64, d: i64) -> Num {
    Num::ratio(n, d)
}

// ---- Display

#[test]
fn display_amounts() {
    deep(|| {
        let (yen, euro, hour) = (Unit::new("JPY", "", Some(0), ""), Unit::new("EUR", "", Some(2), "€"), Unit::plain("hour"));
        assert_eq!(money_in(int(800), &yen).to_string(), "800 JPY");
        assert_eq!(money_in(ratio(147050, 100), &euro).to_string(), "€1,470.50");
        assert_eq!(money(int(-5)).to_string(), "-$5.00");
        assert_eq!(arith("/", &money(int(30)), &money_in(int(1), &hour)).unwrap().to_string(), "$30.00/hour");
        assert_eq!(money(ratio(75, 8)).to_string(), "$9.375");
    })
}

#[test]
fn display_rounding_to_the_least_part() {
    deep(|| {
        let (yen, dinar) = (Unit::new("JPY", "", Some(0), ""), Unit::new("KWD", "", Some(3), ""));
        assert_eq!(call("minor", &[money_in(ratio(1005, 10), &yen)]).unwrap(), money_in(int(101), &yen));
        assert_eq!(call("minor", &[money_in(ratio(12345, 10000), &dinar)]).unwrap(), money_in(ratio(1235, 1000), &dinar));
        let e = call("minor", &[money_in(int(1), &Unit::plain("XAU"))]).unwrap_err();
        assert!(e.0.contains("no least part"), "{}", e);
    })
}

#[test]
fn display_units_cancel() {
    deep(|| {
        let hour = Unit::plain("hour");
        let rate = arith("/", &money(int(30)), &money_in(int(1), &hour)).unwrap();
        assert_eq!(arith("*", &rate, &money_in(int(46), &hour)).unwrap(), money(int(1380)));
        assert_eq!(arith("/", &money(int(5)), &money(int(2))).unwrap(), Value::Num(ratio(5, 2)));
        assert_eq!(call("unit_of", &[rate]).unwrap(), Value::sym("USD/hour"));
    })
}

// ---- Declared

/// What is owed, by its key written out, and the model it is owed in.
fn owed(f: &Files, rules: &str, events: &str) -> (BTreeMap<String, Cell>, Model) {
    let m = f.model(rules, events, None);
    let out = m.obligations().into_iter()
        .map(|(k, c)| (k.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" "), c)).collect();
    (out, m)
}

fn winner_of(m: &Model, c: &Cell) -> Value {
    m.insts[m.winner(c).unwrap()].value.clone().unwrap()
}

#[test]
fn declared_currencies() {
    deep(|| {
        let f = Files::new();
        let (owed, m) = owed(&f, &(currencies() + "fact sold(S, B) = P\n    attested by S\n\
                                    rule 1\n    owes(B, S, :sale, :one) = P  due 2026-01-01\n\
                                    \x20   when\n        sold(S, B) = P\n"),
                             "event sold(a, b) = €1,470.50 on 2026-01-01 attested by a\n\
                              event sold(c, d) = 800 JPY on 2026-01-01 attested by c\n");
        let mut got: Vec<String> = owed.values().map(|c| winner_of(&m, c).to_string()).collect();
        got.sort();
        assert_eq!(got, ["800 JPY", "€1,470.50"]);
    })
}

#[test]
fn declared_a_sign_or_a_code_nobody_declared() {
    deep(|| {
        let f = Files::new();
        f.refuses("rule 1\n    p(1) = €5\n", "no unit is written €");
        f.refuses("rule 1\n    p(1) = 5 EUR\n", "did not expect 'EUR'");
    })
}

#[test]
fn declared_declarations_refused() {
    deep(|| {
        let f = Files::new();
        for (text, saying) in [("unit points \"x\"\nunit points \"y\"\n", "already a unit points"),
                               ("unit CAD \"Canadian dollar\" minor 2 written $\n", r"\$ already writes USD"),
                               ("unit pts \"points\" written p\n", "one currency sign"),
                               ("unit for \"x\"\n", "cannot be the name")] {
            f.refuses(text, saying);
        }
    })
}

#[test]
fn declared_rates_and_hours() {
    deep(|| {
        let f = Files::new();
        let (owed, m) = owed(&f, "unit hour \"an hour of work\"\n\
                                  fact worked(E, W) = H\n    attested by E\n\
                                  rule 1\n    owes(E, W, :wages, :one) = $30 / 1 hour * H  due 2026-01-01\n\
                                  \x20   when\n        worked(E, W) = H\n",
                             "event worked(a, b) = 46 hour on 2026-01-01 attested by a\n");
        assert_eq!(winner_of(&m, &owed["a b wages one"]), money(int(1380)));
    })
}

#[test]
fn declared_an_obligation_must_be_an_amount() {
    deep(|| {
        let f = Files::new();
        let (owed, m) = owed(&f, "fact f(X) = N\n    attested by X\n\
                                  rule 1\n    owes(X, :b, :k, :one) = N * 5  due 2026-01-01\n    when\n        f(X) = N\n",
                             "event f(a) = 2 on 2026-01-01 attested by a\n");
        let issues = m.cell_issues(&owed["a b k one"]);
        assert!(issues.iter().next().unwrap().text.contains("an obligation is an amount in one unit"));
    })
}

#[test]
fn declared_mixing_units_is_an_issue() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(&(currencies() + "fact f(X) = V\n    attested by X\nfact g(X) = V\n    attested by X\n\
                                               rule 1\n    p(X) = A + B\n    when\n        f(X) = A\n        g(X) = B\n"),
                            "event f(a) = $5 on 2026-01-01 attested by a\n\
                             event g(a) = 5 JPY on 2026-01-01 attested by a\n", None);
        let cell = m.cell("p", &sym(&["a"])).unwrap();
        assert!(m.undecided(&cell));
        assert!(m.cell_issues(&cell).iter().next().unwrap().text.contains("USD and JPY are different units"));
    })
}

#[test]
fn declared_a_table_of_rates() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(&(currencies() + "table fx\n    rate(From, To) = R\n    row EUR USD (1.08 USD / 1 EUR)\n"), "", None);
        assert_eq!(winner_value(&mut m, "rate", &sym(&["EUR", "USD"])).to_string(), "$1.08/EUR");
    })
}

// ---- Payment
// A payment discharges what is owed only in the unit owed, unless the creditor accepts another;
// and under the FLSA, scrip does not pay wages.

fn ledger(kind_accepted: &str, payment: &str) -> Value {
    let f = Files::new();
    let root = root();
    f.write("scrip.brac", &format!("contract scrip \"Company scrip\" between acme, ana\n\
                                    use \"{}/examples/ana/contract.brac\"\n\
                                    unit acme_scrip \"Acme store scrip\" minor 2\n\
                                    rule 1\n    accepts(:ana, :acme, :{}, :acme_scrip) = $1 / 1 acme_scrip\n",
                                   root.display(), kind_accepted));
    let path = f.write("l.brac", &format!("ledger l\nuse \"{}/examples/ana/ledger.brac\"\n\
                                           use \"scrip.brac\"\n\
                                           event signed(scrip, acme) on 2026-01-05 attested by acme\n\
                                           event signed(scrip, ana) on 2026-01-05 attested by ana\n\
                                           event paid(acme, ana, wages, 2026-11-02, s1) = {} \
                                           on 2026-11-13 attested by acme, ana\n",
                                          root.display(), payment));
    let mut m = model_of(&path);
    winner_value(&mut m, "outstanding", &wages())
}

#[test]
fn payment_dollars_pay() {
    deep(|| assert_eq!(ledger("wages", "$1,470"), money(int(0))))
}

#[test]
fn payment_scrip_does_not_pay_wages() {
    deep(|| assert_eq!(ledger("wages", "1470 acme_scrip"), money(int(1470))))
}

#[test]
fn payment_an_unaccepted_unit_does_not_pay() {
    deep(|| assert_eq!(ledger("purchase", "1470 acme_scrip"), money(int(1470))))
}

// ---- Points

#[test]
fn points_rewards() {
    deep(|| {
        let m = model_of(&root().join("examples").join("points").join("ledger.brac"));
        assert!(m.warnings.is_empty(), "{:?}", m.warnings);
        let points = Unit::plain("cafe_points");
        let balance: BTreeMap<String, Value> = m.cells("balance").unwrap().iter()
            .map(|(k, c)| (k[2].to_string(), winner_of(&m, c))).collect();
        assert_eq!(balance["2026-07-01"], money_in(int(30), &points));
        for p in ["taken", "lapsed", "balance"] {
            assert!(m.cells(p).unwrap().values().all(|c| !m.undecided(c)), "{}", p);
        }
    })
}
