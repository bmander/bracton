//! What the language says in fewer rules: a value otherwise, a column of ranges in a table, a table
//! read for a period, rates applied a slice at a time, a choice among values, and rounding up.

mod common;

use bracton::engine::Model;
use bracton::proof::{render, verify, Of};
use bracton::values::Value;
use common::*;

/// The value that holds, written out; "None" if nothing does, "undecided" if it turns on a question.
fn shown(h: Holds) -> String {
    match h {
        Holds::Nothing => "None".into(),
        Holds::Undecided => "undecided".into(),
        Holds::Value(v) => v.to_string(),
    }
}

/// The proof of what holds for pred(args), which must be checked, as its lines.
fn proof(m: &mut Model, pred: &str, args: &[Value]) -> Vec<String> {
    let c = m.cell(pred, args).unwrap_or_else(|| panic!("no cell {}{:?}", pred, args));
    let w = m.winner(&c).unwrap_or_else(|| panic!("no winner for {}{:?}", pred, args));
    verify(m, w).unwrap_or_else(|e| panic!("{}{:?}: {}", pred, args, e));
    render(m, Of::Inst(w))
}

fn issue_texts(m: &mut Model, pred: &str, args: &[Value]) -> Vec<String> {
    let c = m.cell(pred, args).unwrap_or_else(|| panic!("no cell {}{:?}", pred, args));
    m.cell_issues(&c).iter().map(|i| i.text.clone()).collect()
}

// ---------------------------------------------------------------- otherwise

const MONTHS: &str = concat!(
    "fact months(X, Y) = M\n    attested by X\n    otherwise 12\n",
    "fact gross(X, Y) = G\n    attested by X\n",
    "term credit(X, Y) = C otherwise $0 \"a credit, if any\"\n",
    "rule c\n    credit(X, Y) = $5\n    when\n        gross(X, Y) = G\n        G > $100\n",
    "rule 1\n    per_month(X, Y) = G / M\n    when\n        gross(X, Y) = G\n        months(X, Y) = M\n",
    "rule 2\n    net(X, Y) = G - credit(X, Y)\n    when\n        gross(X, Y) = G\n",
    "rule 3\n    stated(X, Y)\n    when\n        gross(X, Y) = _\n        not months(X, Y) = _\n",
    "rule 4\n    counted(X, Y) = sum of months(X, Y)\n    when\n        gross(X, Y) = _\n",
    "rule 5\n    quarterly(X, Y)\n    when\n        gross(X, Y) = _\n        months(X, Y) = 3\n",
);

#[test]
fn otherwise_a_value_where_nothing_is_stated() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(MONTHS, concat!(
            "event gross(a, 2026) = $1,200 on 2026-01-01 attested by a\n",
            "event gross(b, 2026) = $90 on 2026-01-01 attested by b\n",
            "event months(b, 2026) = 3 on 2026-01-01 attested by b\n"), None);
        assert_eq!(shown(value(&mut m, "per_month", &[s("a"), int(2026)])), "$100.00");
        assert_eq!(shown(value(&mut m, "per_month", &[s("b"), int(2026)])), "$30.00");
        // read in an expression, a term with nothing concluded takes its value otherwise
        assert_eq!(shown(value(&mut m, "net", &[s("a"), int(2026)])), "$1,195.00");
        assert_eq!(shown(value(&mut m, "net", &[s("b"), int(2026)])), "$90.00");
        // a value otherwise is not stated: a negation and an aggregate see only what is
        assert_eq!(value(&mut m, "stated", &[s("a"), int(2026)]), Holds::Value(Value::Bool(true)));
        assert_eq!(value(&mut m, "stated", &[s("b"), int(2026)]), Holds::Nothing);
        assert_eq!(shown(value(&mut m, "counted", &[s("a"), int(2026)])), "0");
        // nor does a premise that asks for another value take it
        assert_eq!(value(&mut m, "quarterly", &[s("a"), int(2026)]), Holds::Nothing);
        assert_eq!(value(&mut m, "quarterly", &[s("b"), int(2026)]), Holds::Value(Value::Bool(true)));
        let lines = proof(&mut m, "per_month", &[s("a"), int(2026)]);
        assert!(lines.iter().any(|l| l.trim() == "months(a, 2026) = 12    [nothing stated: the value otherwise]"),
            "{:#?}", lines);
        let lines = proof(&mut m, "net", &[s("b"), int(2026)]);
        assert!(lines.iter().any(|l| l.trim() == "credit(b, 2026) = $0.00    [nothing concluded: the value otherwise]"),
            "{:#?}", lines);
    })
}

#[test]
fn otherwise_from_the_arguments() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact limit(X, Y) = L\n    attested by X\n    otherwise $100 * Y\n",
                            "fact n(X, Y)\n    attested by X\n",
                            "rule 1\n    cap(X, Y) = L\n    when\n        n(X, Y)\n        limit(X, Y) = L\n");
        let mut m = f.model(rules, "event n(a, 3) on 2026-01-01 attested by a\n", None);
        assert_eq!(shown(value(&mut m, "cap", &[s("a"), int(3)])), "$300.00");
    })
}

#[test]
fn otherwise_refused() {
    let f = Files::new();
    f.refuses("fact n(X)\n    attested by X\n    otherwise 3\n", "n has no value to take otherwise");
    f.refuses("fact n(X) = V\n    attested by X\n    otherwise Y\n", "n has no argument Y");
    f.refuses("fact n(X) = V\n    attested by X\n    otherwise m(X)\n", "from its arguments alone, reading nothing");
    f.refuses("fact n(X) = V: amount\n    attested by X\n    otherwise 3\n", "otherwise: V is an amount");
}

// ---------------------------------------------------------------- one of, ceiling

#[test]
fn one_of_and_ceiling() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact kind(X) = K\n    attested by X\n",
                            "rule 1\n    listed(X)\n    when\n        kind(X) = K\n        K = one of (:a, :b)\n",
                            "rule 2\n    other(X)\n    when\n        kind(X) = K\n        K != one of (:a, :b)\n",
                            "rule 3\n    rounded(X) = ceiling($48,600.50, $1,000)\n    when\n        kind(X) = _\n");
        let mut m = f.model(rules, concat!("event kind(a) = :a on 2026-01-01 attested by a\n",
                                           "event kind(c) = :c on 2026-01-01 attested by c\n"), None);
        assert_eq!(value(&mut m, "listed", &[s("a")]), Holds::Value(Value::Bool(true)));
        assert_eq!(value(&mut m, "listed", &[s("c")]), Holds::Nothing);
        assert_eq!(value(&mut m, "other", &[s("a")]), Holds::Nothing);
        assert_eq!(value(&mut m, "other", &[s("c")]), Holds::Value(Value::Bool(true)));
        assert_eq!(shown(value(&mut m, "rounded", &[s("a")])), "$49,000.00");
        proof(&mut m, "listed", &[s("a")]);
        proof(&mut m, "other", &[s("c")]);
        f.refuses("fact kind(X) = K\n    attested by X\nrule 1\n    p(X)\n    when\n        kind(X) = K\n        K < one of (:a, :b)\n",
                  "one of .* is compared with = or !=");
    })
}

// ---------------------------------------------------------------- ranges

const TIERS: &str = concat!(
    "fact gross(X) = G\n    attested by X\nfact kind(X) = K\n    attested by X\n",
    "table tiers \"the rate, by kind and gross\" otherwise unencoded\n",
    "    rate(Kind, from Gross) = Rate\n",
    "    row a $0                      1%\n",
    "    row a $1,000..$4,999.99       2%\n",
    "    row a $10,000                 unencoded\n",
    "    row _ $0                      9%\n",
    "rule 1\n    tax(X) = G * R\n    when\n        gross(X) = G\n        kind(X) = K\n        rate(K, G) = R\n",
);

#[test]
fn ranges_a_row_for_each_range() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(TIERS, concat!(
            "event gross(p) = $999.99 on 2026-01-01 attested by p\nevent kind(p) = :a on 2026-01-01 attested by p\n",
            "event gross(q) = $1,000 on 2026-01-01 attested by q\nevent kind(q) = :a on 2026-01-01 attested by q\n",
            "event gross(r) = $5,000 on 2026-01-01 attested by r\nevent kind(r) = :a on 2026-01-01 attested by r\n",
            "event gross(s) = $20,000 on 2026-01-01 attested by s\nevent kind(s) = :a on 2026-01-01 attested by s\n",
            "event gross(t) = $5,000 on 2026-01-01 attested by t\nevent kind(t) = :b on 2026-01-01 attested by t\n"), None);
        assert_eq!(shown(value(&mut m, "tax", &[s("p")])), "$9.9999");
        assert_eq!(shown(value(&mut m, "tax", &[s("q")])), "$20.00");
        // between a row's end and the next row's start: no row, and here that is a gap
        assert_eq!(value(&mut m, "tax", &[s("r")]), Holds::Undecided);
        assert_eq!(issue_texts(&mut m, "tax", &[s("r")]), vec!["not encoded: the rate, by kind and gross: rate(a, $5,000.00)"]);
        // a row whose value is not encoded
        assert_eq!(value(&mut m, "tax", &[s("s")]), Holds::Undecided);
        // a row for any kind
        assert_eq!(shown(value(&mut m, "tax", &[s("t")])), "$450.00");
        let lines = proof(&mut m, "tax", &[s("q")]);
        assert!(lines.iter().any(|l| l.trim().starts_with("rate(a, $1,000.00..$4,999.99) = 0.02")), "{:#?}", lines);
        proof(&mut m, "tax", &[s("p")]);
        proof(&mut m, "tax", &[s("t")]);
    })
}

#[test]
fn ranges_above() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact gross(X) = G\n    attested by X\n",
                            "table tiers\n    rate(above Gross) = Rate\n    row $0  1%\n    row $1,000  2%\n",
                            "rule 1\n    r(X) = R\n    when\n        gross(X) = G\n        rate(G) = R\n");
        let mut m = f.model(rules, concat!("event gross(p) = $1,000 on 2026-01-01 attested by p\n",
                                           "event gross(q) = $1,000.01 on 2026-01-01 attested by q\n",
                                           "event gross(z) = $0 on 2026-01-01 attested by z\n"), None);
        assert_eq!(shown(value(&mut m, "r", &[s("p")])), "1/100");
        assert_eq!(shown(value(&mut m, "r", &[s("q")])), "1/50");
        assert_eq!(value(&mut m, "r", &[s("z")]), Holds::Nothing);
    })
}

#[test]
fn ranges_refused() {
    let f = Files::new();
    f.refuses("table t\n    rate(from G) = R\n    row $0..$100  1%\n    row $100  2%\n", "overlaps");
    f.refuses("table t\n    rate(from G) = R\n    row $10..$5  1%\n", "ends at \\$5.00, before it starts");
    f.refuses("table t\n    rate(from G, from H) = R\n    row 1 2 1%\n", "one column of ranges");
    f.refuses("table t\n    rate(G) = R\n    row _  1%\n    row _  2%\n", "the same row");
    f.refuses("table t\n    rate(from G) = R\n    row _  1%\n", "starts somewhere, not at _");
    // above: the next row may start where this one ends
    f.program("table t\n    rate(above G) = R\n    row $0..$100  1%\n    row $100  2%\n", "").unwrap();
}

// ---------------------------------------------------------------- a period

const GAMBLING: &str = concat!(
    "fact gross(X, Y) = G\n    attested by X\nfact sold(X) = D\n    attested by X\n",
    "table gambling \"the additional tax for problem gambling\"\n",
    "    gamble_rate(from Day) = Rate\n    row ..2024-06-30  0.2%\n    row 2024-07-01  0.26%\n",
    "table refinery \"one rate in two rows\"\n",
    "    refinery_rate(from Day) = Rate\n    row 2021-01-01..2021-06-30  3%\n    row 2021-07-01  3%\n    row 2022-07-01  4%\n",
    "rule 1\n    tax(X, Y) = G * gamble_rate(calendar_year(Y))\n    when\n        gross(X, Y) = G\n",
    "rule 2\n    daily(X) = R\n    when\n        sold(X) = D\n        gamble_rate(D) = R\n",
    "rule 3\n    ref(X, Y) = R\n    when\n        gross(X, Y) = _\n        refinery_rate(calendar_year(Y)) = R\n",
);

#[test]
fn ranges_read_for_a_period() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(GAMBLING, concat!(
            "event gross(a, 2023) = $1,000 on 2026-01-01 attested by a\n",
            "event gross(a, 2024) = $1,000 on 2026-01-01 attested by a\n",
            "event gross(a, 2025) = $1,000 on 2026-01-01 attested by a\n",
            "event gross(a, 2021) = $1,000 on 2026-01-01 attested by a\n",
            "event gross(a, 2022) = $1,000 on 2026-01-01 attested by a\n",
            "event sold(p) = 2024-06-30 on 2026-01-01 attested by p\n",
            "event sold(q) = 2024-07-01 on 2026-01-01 attested by q\n"), None);
        assert_eq!(shown(value(&mut m, "tax", &[s("a"), int(2023)])), "$2.00");
        assert_eq!(shown(value(&mut m, "tax", &[s("a"), int(2025)])), "$2.60");
        // a year in which the rate changes
        assert_eq!(value(&mut m, "tax", &[s("a"), int(2024)]), Holds::Undecided);
        assert_eq!(issue_texts(&mut m, "tax", &[s("a"), int(2024)]), vec![
            "not encoded: how gamble_rate(2024-01-01..2024-12-31) is read: it changes on 2024-07-01: 0.002, then 0.0026"]);
        // a day is on one side or the other
        assert_eq!(shown(value(&mut m, "daily", &[s("p")])), "1/500");
        assert_eq!(shown(value(&mut m, "daily", &[s("q")])), "13/5000");
        // rows that give the same value over all of the year
        assert_eq!(shown(value(&mut m, "ref", &[s("a"), int(2021)])), "3/100");
        assert_eq!(value(&mut m, "ref", &[s("a"), int(2022)]), Holds::Undecided);
        let lines = proof(&mut m, "tax", &[s("a"), int(2023)]);
        assert!(lines.iter().any(|l| l.trim().starts_with("gamble_rate(..2024-06-30) = 0.002")), "{:#?}", lines);
        proof(&mut m, "ref", &[s("a"), int(2021)]);
        proof(&mut m, "daily", &[s("q")]);
    })
}

// ---------------------------------------------------------------- marginal

const ESTATE: &str = concat!(
    "fact taxable(E) = T\n    attested by E\nfact schedule(E) = S\n    attested by E\n",
    "table rates \"the rates\"\n    estate_rate(Schedule, from Over) = Rate\n",
    "    row standard $0  10%\n    row standard $1,000,000  14%\n    row standard $2,000,000  15%\n",
    "    row higher $0  10%\n    row higher $1,000,000  15%\n",
    "rule 1\n    tax(E) = cents(Tax)\n    when\n        taxable(E) = T\n        schedule(E) = S\n",
    "        Tax = marginal of estate_rate(S, Over) by Over at T\n",
);

#[test]
fn marginal_each_rate_on_its_slice() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(ESTATE, concat!(
            "event taxable(a) = $1,500,000 on 2026-01-01 attested by a\nevent schedule(a) = :standard on 2026-01-01 attested by a\n",
            "event taxable(b) = $2,500,000 on 2026-01-01 attested by b\nevent schedule(b) = :standard on 2026-01-01 attested by b\n",
            "event taxable(c) = $1,500,000 on 2026-01-01 attested by c\nevent schedule(c) = :higher on 2026-01-01 attested by c\n",
            "event taxable(z) = $0 on 2026-01-01 attested by z\nevent schedule(z) = :standard on 2026-01-01 attested by z\n"), None);
        assert_eq!(shown(value(&mut m, "tax", &[s("a")])), "$170,000.00");
        assert_eq!(shown(value(&mut m, "tax", &[s("b")])), "$315,000.00");
        assert_eq!(shown(value(&mut m, "tax", &[s("c")])), "$175,000.00");
        assert_eq!(shown(value(&mut m, "tax", &[s("z")])), "$0.00");
        let lines = proof(&mut m, "tax", &[s("a")]);
        let parts: Vec<&str> = lines.iter().map(|l| l.trim()).filter(|l| l.contains(" above ")).collect();
        assert_eq!(parts, vec!["$1,000,000.00 above $0.00 at 0.1 = $100,000.00",
                               "$500,000.00 above $1,000,000.00 at 0.14 = $70,000.00"]);
        proof(&mut m, "tax", &[s("z")]);
    })
}

#[test]
fn marginal_by_rules() {
    deep(|| {
        // thresholds worked out by rules, not written in a table
        let f = Files::new();
        let rules = concat!("fact income(X) = I\n    attested by X\nfact index(Y) = F\n    attested by :irs\n",
                            "rule low\n    bracket(Y, $0) = 10%\n    when\n        index(Y) = _\n",
                            "rule high\n    bracket(Y, T) = 20%\n    when\n        index(Y) = F\n        T = nearest($10,000 * F, $50)\n",
                            "rule 1\n    tax(X, Y) = marginal of bracket(Y, Over) by Over at I\n    when\n        income(X) = I\n        index(Y) = _\n");
        let mut m = f.model(rules, concat!("event income(a) = $20,000 on 2026-01-01 attested by a\n",
                                           "event index(2026) = 1.1 on 2026-01-01 attested by irs\n"), None);
        assert_eq!(shown(value(&mut m, "tax", &[s("a"), int(2026)])), "$2,900.00");
        proof(&mut m, "tax", &[s("a"), int(2026)]);
    })
}
