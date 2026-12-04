//! Oregon withholding against the tables of 150-206-430 (2026).
//!
//! The rules are the computer formula of 150-206-436, and were frozen before the tables were opened.
//! The tables do not follow the formula. What they do was worked out afterwards, from the
//! differences, and is the list in `Tables` below; so that all the amounts come out with these
//! adjustments is a description of the tables, and not evidence that the rules are right.

mod common;
mod support;

use bracton::date::Date;
use bracton::engine::{Model, Suppose};
use bracton::lang::{self, Event, Expr, Program};
use bracton::num::Num;
use bracton::proof::verify;
use bracton::values::{money, Value};
use common::*;
use num_bigint::BigInt;
use std::collections::HashMap;
use std::rc::Rc;
use support::{event, fact, got, is, on, pay_day, read_rows, round_half_up, Got};

type Row = HashMap<String, String>;

fn periods(frequency: &str) -> i64 {
    match frequency {
        "monthly" => 12,
        "semimonthly" => 24,
        "biweekly" => 26,
        "weekly" => 52,
        "daily" => 260,
        other => panic!("no such frequency: {}", other),
    }
}

fn old() -> Value {
    day(2019, 1, 1)
}

fn firm() -> Value {
    Value::sym("firm")
}

fn s(name: &str) -> Value {
    Value::sym(name)
}

/// (status, allowances); 3 to 14 are one column for single or married.
fn columns() -> Vec<(&'static str, i64)> {
    let mut out: Vec<(&str, i64)> = (0..3).map(|n| ("single", n)).collect();
    out.extend((0..3).map(|n| ("married", n)));
    out.extend((3..15).map(|n| ("either", n)));
    out
}

/// How the published tables part from the formula and from the federal rules.
#[derive(Clone, Copy, Debug, Default)]
struct Tables {
    no_leading_credit: bool,    // below $50,000 the formula starts "263 +"; the tables don't
    single_base: bool,          // federal base for married at 12% is $1,240, not $2,480
    last_row_bottom: bool,      // the short last row uses its bottom, but not biweekly
    ties_down: bool,            // exactly 50 cents is dropped
}

const AS_WRITTEN: Tables = Tables { no_leading_credit: false, single_base: false, last_row_bottom: false, ties_down: false };
const AS_PRINTED: Tables = Tables { no_leading_credit: true, single_base: true, last_row_bottom: true, ties_down: true };

fn load_rules() -> Program {
    lang::load(&root().join("cases").join("oregon_wages.brac"), None).unwrap_or_else(|e| panic!("{}", e))
}

fn program_for(tables: Tables) -> Program {
    let mut program = load_rules();
    for r in program.rules.iter_mut() {
        let Some(head) = r.head.as_mut().filter(|h| !h.args.is_empty()) else { continue };
        let last = head.args.len() - 1;
        let base = head.args[last].lit_value().and_then(|v| v.as_qty()).map(|q| q.amount.clone());
        let new = if tables.no_leading_credit && &*r.label == "oregon/low" {
            Some(base.unwrap().sub(&Num::int(263)))
        } else if tables.single_base && &*r.label == "fit/p12-standard-joint" && base == Some(Num::int(2480)) {
            Some(Num::int(1240))
        } else {
            None
        };
        if let Some(amount) = new {
            head.args[last] = Expr::Lit(money(amount));
            r.key.args = head.args.clone();
        }
    }
    program
}

type Federal = fn(&Value, &str, i64) -> Vec<Event>;

fn old_form(w: &Value, status: &str, n: i64) -> Vec<Event> {
    vec![event("old_w4", vec![firm(), w.clone(), old()], s(status), "w"),
         event("old_w4_allowances", vec![firm(), w.clone(), old()], Value::int(n), "w")]
}

fn new_form(w: &Value, status: &str, _n: i64) -> Vec<Event> {
    vec![event("w4", vec![firm(), w.clone(), day(2026, 1, 1)], s(if status == "married" { "joint" } else { "single" }), "w")]
}

fn rounded(exact: &Num, tables: Tables) -> BigInt {
    if tables.ties_down && exact.sub(&Num::from_bigint(exact.floor())) == Num::ratio(1, 2) {
        return exact.floor();
    }
    round_half_up(exact)
}

/// One worker for each column, at the middle of the range (or where the tables have it).
fn row_model(program: &Program, row: &Row, either: &str, federal: Federal, tables: Tables, last: bool) -> Vec<BigInt> {
    let (low, high) = (support::decimal(&row["at_least"]), support::decimal(&row["less_than"]));
    let bottom = tables.last_row_bottom && last && row["frequency"] != "biweekly";
    let wage = money(if bottom { low } else { low.add(&high).div(&Num::int(2)) });
    let mut events = vec![];
    for (i, (status, n)) in columns().into_iter().enumerate() {
        let w = s(&format!("w{}", i));
        let status = if status == "either" { either } else { status };
        events.push(event("wages_paid", vec![firm(), w.clone(), Value::Date(pay_day())], wage.clone(), "w"));
        events.push(event("paid_every", vec![firm(), w.clone()], s(&row["frequency"]), "w"));
        events.push(fact("works_in_oregon", vec![firm(), w.clone()]));
        events.push(event("or_w4", vec![firm(), w.clone(), day(2026, 1, 1)], s(status), "w"));
        events.push(event("or_w4_allowances", vec![firm(), w.clone(), day(2026, 1, 1)], Value::int(n), "w"));
        events.extend(federal(&w, status, n));
    }
    let mut p = program.clone();
    p.events = events;
    let mut m = Model::new(Rc::new(p), None, Suppose::new());
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let mut out = vec![];
    for i in 0..columns().len() {
        let args = [firm(), s(&format!("w{}", i)), Value::Date(pay_day())];
        let cell = m.cell("or_tax", &args).unwrap();
        let tax = m.winner(&cell).unwrap();
        verify(&mut m, tax).unwrap_or_else(|e| panic!("{}", e));
        let amount = m.insts[tax].value.as_ref().unwrap().as_qty().unwrap().amount.clone();
        let exact = amount.div(&Num::int(periods(&row["frequency"])));
        out.push(rounded(&exact, tables));
    }
    out
}

/// (cells, wrong): each wrong one as (row, column, what the table says, what the rules say).
fn score(tables: Tables, either: &str, federal: Federal, every: usize) -> (usize, Vec<(Row, usize, BigInt, BigInt)>) {
    let rows = read_rows(&root().join("cases").join("oregon-2026.csv"));
    let mut last: HashMap<String, usize> = HashMap::new();
    for (n, r) in rows.iter().enumerate() {
        last.insert(r["frequency"].clone(), n);
    }
    let program = program_for(tables);
    let (mut cells, mut wrong) = (0, vec![]);
    for (n, row) in rows.iter().enumerate() {
        let is_last = last[&row["frequency"]] == n;
        if n % every != 0 && !is_last {
            continue;
        }
        let found = row_model(&program, row, either, federal, tables, is_last);
        let want: Vec<&str> = row["amounts"].split_whitespace().collect();
        assert_eq!(found.len(), want.len());
        for (i, (mine, want)) in found.into_iter().zip(want).enumerate() {
            cells += 1;
            let want: BigInt = want.parse().unwrap();
            if mine != want {
                wrong.push((row.clone(), i, want, mine));
            }
        }
    }
    (cells, wrong)
}

// ---- the published tables: part of them. `report`, which is ignored unless asked for
// (cargo test --release --test oregon -- --ignored --nocapture), does all of them.

/// If this fails because they agree, the state has mended one or the other.
#[test]
fn tables_differ_from_the_formula() {
    deep(|| {
        let (cells, wrong) = score(AS_WRITTEN, "married", old_form, 20);
        assert!(wrong.len() > cells / 4, "{} of {}", wrong.len(), cells);
    })
}

#[test]
fn tables_as_described() {
    deep(|| {
        let (cells, wrong) = score(AS_PRINTED, "married", old_form, 8);
        assert!(cells > 500, "{}", cells);
        for (_, _, want, mine) in &wrong {        // unexplained: some daily amounts, and ties
            assert!((want - mine).magnitude() <= &1u32.into(), "{} {}", want, mine);
        }
        assert!(wrong.len() < 10, "{:?}", wrong);
    })
}

/// All of the tables, as `python3 -m tests.test_oregon` reported them.
#[test]
#[ignore = "a report, not a test: all of the tables, every way"]
fn report() {
    deep(|| {
        println!("the formula as written, 3 or more allowances taken as single or as married:");
        for either in ["single", "married"] {
            for (name, federal) in [("old_form", old_form as Federal), ("new_form", new_form as Federal)] {
                let (cells, wrong) = score(AS_WRITTEN, either, federal, 1);
                println!("  {}, federal {}: {} of {} agree", either, name, cells - wrong.len(), cells);
            }
        }
        let (cells, wrong) = score(Tables { no_leading_credit: true, ..Tables::default() }, "married", old_form, 1);
        println!("without the leading credit: {} of {}", cells - wrong.len(), cells);
        let (cells, wrong) = score(AS_PRINTED, "married", old_form, 1);
        println!("with every adjustment: {} of {}", cells - wrong.len(), cells);
        for (row, i, want, mine) in wrong.iter().take(20) {
            println!("    {} {} {:?} {} {}", row["frequency"], row["at_least"], columns()[*i], want, mine);
        }
    })
}

// ---- the formula: worked by hand from 150-206-436. Paid monthly; federal tax given, so as to be exact.

struct Pay {
    federal: Num,
    day: Date,
    frequency: &'static str,
    pred: &'static str,
}

impl Default for Pay {
    fn default() -> Pay {
        Pay { federal: Num::zero(), day: pay_day(), frequency: "monthly", pred: "or_withholding" }
    }
}

fn result_as(wage: i64, more: Vec<Event>, pay: Pay) -> Got {
    let w = s("w");
    let mut events = vec![event("wages_paid", vec![firm(), w.clone(), Value::Date(pay.day)], money(Num::int(wage)), "w"),
                          event("paid_every", vec![firm(), w.clone()], s(pay.frequency), "w"),
                          fact("works_in_oregon", vec![firm(), w.clone()]),
                          event("federal_given", vec![firm(), w.clone(), Value::Date(pay.day)], money(pay.federal), "firm")];
    events.extend(more);
    let mut p = load_rules();
    p.events = events;
    let mut m = Model::new(Rc::new(p), None, Suppose::new());
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let cell = m.cell(pay.pred, &[firm(), w, Value::Date(pay.day)]);
    got(&mut m, cell, true)
}

fn result(wage: i64, more: Vec<Event>) -> Got {
    result_as(wage, more, Pay::default())
}

fn federal(amount: Num) -> Pay {
    Pay { federal: amount, ..Pay::default() }
}

fn form_at(status: &str, allowances: i64, at: Date) -> Vec<Event> {
    vec![event("or_w4", vec![firm(), s("w"), Value::Date(at)], s(status), "w"),
         event("or_w4_allowances", vec![firm(), s("w"), Value::Date(at)], Value::int(allowances), "w")]
}

fn form(status: &str, allowances: i64) -> Vec<Event> {
    form_at(status, allowances, date(2026, 1, 1))
}

fn with(mut events: Vec<Event>, more: Vec<Event>) -> Vec<Event> {
    events.extend(more);
    events
}

#[test]
fn example_1_by_the_month() {
    deep(|| {
        // $1,788.875 / 12. A twelfth of $25,000 is not a whole number of cents, so a nearby wage:
        // 2,100 * 12 = 25,200; less 1,200 and 2,910 = 21,090; the same base
        assert_eq!(result_as(2100, form("single", 0), federal(Num::int(100))), is("$149.07"));
    })
}

#[test]
fn no_statement_is_eight_percent() {
    deep(|| {
        assert_eq!(result(2100, vec![]), is("$168.00"));
    })
}

#[test]
fn allowances() {
    deep(|| {
        // 1,788.875 - 2 * 263 = 1,262.875; / 12
        assert_eq!(result_as(2100, form("single", 2), federal(Num::int(100))), is("$105.24"));
    })
}

#[test]
fn three_allowances_use_the_married_column() {
    deep(|| {
        // 25,200 - 1,200 - 5,820 = 18,180;  695 + 6.75% of 9,080 = 1,307.90;  - 789 = 518.90;  / 12
        assert_eq!(result_as(2100, form("single", 3), federal(Num::int(100))), is("$43.24"));
    })
}

#[test]
fn never_below_zero() {
    deep(|| {
        assert_eq!(result(500, form("single", 5)), is("$0.00"));
    })
}

#[test]
fn the_upper_formula_drops_the_leading_credit() {
    deep(|| {
        // 60,000 - 4,800 - 2,910 = 52,290;  678 + 8.75% of 40,890 = 4,255.875;  / 12
        assert_eq!(result_as(5000, form("single", 0), federal(Num::int(400))), is("$354.66"));
    })
}

#[test]
fn exactly_50_000_is_the_upper_formula() {
    deep(|| {
        assert_eq!(result_as(25000, form("single", 0), Pay { frequency: "semiannually", pred: "or_band", ..Pay::default() }),
                   is("high"));
    })
}

#[test]
fn federal_cap() {
    deep(|| {
        // 120,000, 10,000 of it federal: 8,750 counts.  108,340;  678 + 8.75% of 96,940 = 9,160.25
        assert_eq!(result_as(10000, form("single", 0), federal(Num::ratio(10000, 12))), is("$763.35"));
    })
}

#[test]
fn phase_out_and_no_allowances() {
    deep(|| {
        // example 3's wage, 132,000: the cap is 5,250 and the four allowances count for nothing.
        for (pred, want) in [("or_cap", "$5,250.00"), ("or_allowances", "0")] {
            assert_eq!(result_as(11000, form("single", 4), Pay { pred, ..federal(Num::int(1758)) }), is(want));
        }
    })
}

#[test]
fn single_with_three_keeps_the_single_phase_out() {
    deep(|| {
        assert_eq!(result_as(11000, form("single", 3), Pay { pred: "or_cap", ..Pay::default() }), is("$5,250.00"));
        assert_eq!(result_as(11000, form("married", 3), Pay { pred: "or_cap", ..Pay::default() }), is("$8,750.00"));
    })
}

#[test]
fn top_row() {
    deep(|| {
        // 180,000: cap 0.  177,090;  10,618 + 9.9% of 52,090 = 15,774.91;  / 12
        assert_eq!(result_as(15000, form("single", 0), federal(Num::int(3000))), is("$1,314.58"));
    })
}

#[test]
fn exemption_and_its_lapse() {
    deep(|| {
        let claim = || with(form_at("single", 0, date(2025, 6, 1)),
                            vec![fact("or_w4_exempt", vec![firm(), s("w"), day(2025, 6, 1)])]);
        let on_day = |d: Date| Pay { day: d, ..Pay::default() };
        assert_eq!(result_as(2100, claim(), on_day(date(2026, 2, 15))), Got::Nothing);
        assert_eq!(result_as(2100, claim(), on_day(date(2026, 2, 16))), is("$168.00"));
        let renewed = with(with(claim(), form_at("single", 0, date(2026, 2, 20))),
                           vec![fact("or_w4_exempt", vec![firm(), s("w"), day(2026, 2, 20)])]);
        assert_eq!(result(2100, renewed), Got::Nothing);
    })
}

#[test]
fn extra() {
    deep(|| {
        let extra = event("or_w4_extra", vec![firm(), s("w"), day(2026, 1, 1)], usd("25"), "w");
        assert_eq!(result_as(2100, with(form("single", 0), vec![extra]), federal(Num::int(100))), is("$174.07"));
    })
}

#[test]
fn not_wages() {                   // ORS 316.162(2)
    deep(|| {
        let kind = || event("not_oregon_wages", vec![firm(), s("w")], s("domestic_service"), "w");
        assert_eq!(result(2100, vec![kind()]), Got::Nothing);
        assert_eq!(result_as(2100, with(vec![kind()], form("single", 0)), federal(Num::int(100))), Got::Nothing);
    })
}

#[test]
fn tables_are_an_open_issue() {
    deep(|| {
        let method = event("oregon_method", vec![firm()], s("tables"), "w");
        assert_eq!(result_as(2100, with(form("single", 0), vec![method]), federal(Num::int(100))), on(&["gap"]));
    })
}

#[test]
fn other_years_are_a_gap() {
    deep(|| {
        assert_eq!(result_as(2100, form("single", 0), Pay { day: date(2027, 3, 5), ..Pay::default() }), on(&["gap"]));
    })
}
