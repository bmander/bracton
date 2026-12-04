//! Federal withholding against the wage bracket tables of IRS Publication 15-T (2026).
//!
//! Each amount in those tables is taken to be the percentage method at the middle of the wage
//! range, rounded to the dollar, or in the daily tables to ten cents. The dime was learned from
//! the tables; the rest was said before they were opened. Rounding to the dollar is something an
//! employer may elect, and is a rule. Rounding to ten cents is not, so for the daily tables it is
//! done here.

mod common;
mod support;

use bracton::date::Date;
use bracton::engine::{Cell, Model, Suppose};
use bracton::lang::{self, Event, Expr, Program};
use bracton::num::Num;
use bracton::proof::verify;
use bracton::values::{money, py_str, Value};
use common::*;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use support::{event, fact, got, is, on, pay_day, read_rows, round_half_up, Got};

fn tables() -> PathBuf {
    root().join("cases").join("p15t-2026.csv")
}

const NEW: [(&str, bool); 6] = [("joint", false), ("joint", true), ("head", false), ("head", true),
                                ("single", false), ("single", true)];

type Row = HashMap<String, String>;

fn base_program() -> Program {
    lang::load(&root().join("cases").join("wages.brac"), None).unwrap_or_else(|e| panic!("{}", e))
}

fn s(name: &str) -> Value {
    Value::sym(name)
}

fn int(n: i64) -> Value {
    Value::int(n)
}

fn dollars(text: &str) -> Value {
    money(support::decimal(text))
}

fn amount_of(v: &Value) -> Num {
    v.as_qty().unwrap().amount.clone()
}

/// One worker for each column of a row, paid the middle of its wage range.
fn row_model(program: &Program, row: &Row) -> (Model, Vec<(Option<Cell>, Option<Value>, Value)>) {
    let firm = s("firm");
    let wage = money(support::decimal(&row["at_least"]).add(&support::decimal(&row["less_than"])).div(&Num::int(2)));
    let daily = row["frequency"] == "daily";
    let mut events = if daily { vec![] } else { vec![fact("rounds_withholding", vec![firm.clone(), int(2026)])] };
    let amounts: Vec<&str> = row["amounts"].split_whitespace().collect();
    for i in 0..amounts.len() {
        let w = s(&format!("w{}", i));
        events.push(event("wages_paid", vec![firm.clone(), w.clone(), Value::Date(pay_day())], wage.clone(), "w"));
        events.push(event("paid_every", vec![firm.clone(), w.clone()], s(&row["frequency"]), "w"));
        if row["form"] == "new" {
            let (status, the_box) = NEW[i];
            events.push(event("w4", vec![firm.clone(), w.clone(), day(2026, 1, 1)], s(status), "w"));
            if the_box {
                events.push(fact("w4_two_jobs", vec![firm.clone(), w.clone(), day(2026, 1, 1)]));
            }
        } else {
            let old = day(2019, 1, 1);
            events.push(event("old_w4", vec![firm.clone(), w.clone(), old.clone()], s(&row["marital"]), "w"));
            events.push(event("old_w4_allowances", vec![firm.clone(), w.clone(), old], int(i as i64), "w"));
        }
    }
    let mut p = program.clone();
    p.events = events;
    let mut m = Model::new(Rc::new(p), None, Suppose::new());
    let mut out = vec![];
    for a in amounts {
        let args = [firm.clone(), s(&format!("w{}", out.len())), Value::Date(pay_day())];
        let cell = m.cell("withholding", &args);
        let mut found = cell.as_ref().and_then(|c| m.winner(c)).map(|w| m.insts[w].value.clone().unwrap());
        if daily && found.is_some() {
            let annual = m.cell("annual_tax", &args).unwrap();
            let w = m.winner(&annual).unwrap();
            let exact = amount_of(m.insts[w].value.as_ref().unwrap()).div(&Num::int(260));     // before the cent
            let dimes = round_half_up(&exact.mul(&Num::int(10)));
            found = Some(money(Num::from_bigint(dimes).div(&Num::int(10))));
        }
        out.push((cell, found, dollars(a)));
    }
    (m, out)
}

/// (cells, wrong): each wrong one as (row, column, what the table says, what the rules say).
fn score(program: &Program, rows: &[&Row], check: bool) -> (usize, Vec<(Row, usize, String, String)>) {
    let (mut cells, mut wrong) = (0, vec![]);
    for row in rows {
        let (mut m, results) = row_model(program, row);
        assert!(m.warnings.is_empty(), "{:?}", m.warnings);
        for (i, (cell, found, want)) in results.into_iter().enumerate() {
            cells += 1;
            if found.as_ref() != Some(&want) {
                wrong.push(((*row).clone(), i, py_str(&want), found.map(|v| py_str(&v)).unwrap_or("None".into())));
            } else if check {
                let w = m.winner(cell.as_ref().unwrap()).unwrap();
                verify(&mut m, w).unwrap_or_else(|e| panic!("{}", e));
            }
        }
    }
    (cells, wrong)
}

fn every<T>(items: &[T], n: usize) -> Vec<&T> {
    items.iter().step_by(n).collect()
}

/// Section 4 gives the same tax by the pay period, with thresholds rounded to the dollar. Moving
/// each by at most 50 cents moves the tax by at most 50 cents times the top rate, 18.5 cents.
fn score_manual() -> (usize, Num) {
    let tolerance = Num::ratio(20, 100);
    let (program, firm) = (base_program(), s("firm"));
    let (mut worst, mut points) = (Num::zero(), 0);
    for row in read_rows(&root().join("cases").join("p15t-2026-manual.csv")) {
        let low = support::decimal(&row["at_least"]);
        let high = if row["less_than"].is_empty() { low.mul(&Num::int(3)) } else { support::decimal(&row["less_than"]) };
        for wage in [low.clone(), low.add(&high).div(&Num::int(2))] {
            if wage.is_zero() {
                continue;
            }
            let wage = Num::from_bigint(round_half_up(&wage.mul(&Num::int(100)))).div(&Num::int(100));
            let w = s("w");
            let mut events = vec![event("wages_paid", vec![firm.clone(), w.clone(), Value::Date(pay_day())], money(wage.clone()), "w"),
                                  event("paid_every", vec![firm.clone(), w.clone()], s(&row["frequency"]), "w"),
                                  event("w4", vec![firm.clone(), w.clone(), day(2026, 1, 1)], s(&row["status"]), "w")];
            if row["schedule"] == "checkbox" {
                events.push(fact("w4_two_jobs", vec![firm.clone(), w.clone(), day(2026, 1, 1)]));
            }
            let mut p = program.clone();
            p.events = events;
            let mut m = Model::new(Rc::new(p), None, Suppose::new());
            let cell = m.cell("withholding", &[firm.clone(), w.clone(), Value::Date(pay_day())]).unwrap();
            let winner = m.winner(&cell).unwrap();
            verify(&mut m, winner).unwrap_or_else(|e| panic!("{}", e));
            let rate = support::decimal(&row["rate"]).div(&Num::int(100));
            let want = support::decimal(&row["base"]).add(&wage.sub(&low).mul(&rate));
            let value = m.insts[winner].value.clone().unwrap();
            let off = amount_of(&value).sub(&want).abs();
            points += 1;
            if off > worst {
                worst = off.clone();
            }
            if off > tolerance {
                println!("off by {} {:?} {} {}", off.to_f64(), row, wage.to_f64(), py_str(&value));
            }
        }
    }
    (points, worst)
}

// ---- the published tables: part of them, to be quick. `report`, which is ignored unless asked
// for (cargo test --release --test withholding -- --ignored --nocapture), does all of them.

#[test]
fn brackets() {
    deep(|| {
        let rows = read_rows(&tables());
        let (cells, wrong) = score(&base_program(), &every(&rows, 25), true);
        assert!(cells > 600, "{}", cells);
        assert!(wrong.is_empty(), "{:?}", wrong);
    })
}

#[test]
fn a_wrong_figure_would_show() {
    deep(|| {
        let mut program = base_program();
        for r in program.rules.iter_mut() {
            if &*r.key.pred == "periods" {
                if let Some(head) = r.head.as_mut().filter(|h| h.value == Expr::Lit(int(52))) {
                    head.value = Expr::Lit(int(53));
                }
            }
        }
        let rows = read_rows(&tables());
        let weekly: Vec<Row> = rows.into_iter().filter(|r| r["frequency"] == "weekly").collect();
        assert!(!score(&program, &every(&weekly, 25), false).1.is_empty());
    })
}

/// All of the tables, and section 4, as `python3 -m tests.test_withholding` reported them.
#[test]
#[ignore = "a report, not a test: all of the tables"]
fn report() {
    deep(|| {
        let rows = read_rows(&tables());
        let (cells, wrong) = score(&base_program(), &rows.iter().collect::<Vec<_>>(), false);
        println!("{} of {} published amounts agree", cells - wrong.len(), cells);
        let mut by: BTreeMap<(String, String, String), Vec<(String, String, usize, String, String)>> = BTreeMap::new();
        for (row, i, want, found) in wrong {
            by.entry((row["form"].clone(), row["frequency"].clone(), row["marital"].clone())).or_default()
                .push((row["at_least"].clone(), row["less_than"].clone(), i, want, found));
        }
        for (k, v) in by {
            println!("{:?} {} {:?}", k, v.len(), &v[..v.len().min(8)]);
        }
        let (points, worst) = score_manual();
        let tolerance = Num::ratio(20, 100);
        println!("section 4: {} points, the worst off by {:.3}, {} {:.2}", points, worst.to_f64(),
                 if worst <= tolerance { "within" } else { "OUTSIDE" }, tolerance.to_f64());
    })
}

// ---- forms: worked by hand from Worksheet 1A, $2,000 every two weeks unless it says otherwise.

struct Pay {
    day: Date,
    wage: Num,
    frequency: &'static str,
    pred: &'static str,
}

impl Default for Pay {
    fn default() -> Pay {
        Pay { day: pay_day(), wage: Num::int(2000), frequency: "biweekly", pred: "withholding" }
    }
}

fn withheld_as(pay: Pay, more: Vec<Event>) -> Got {
    let (f, w) = (s("firm"), s("w"));
    let mut events = vec![event("wages_paid", vec![f.clone(), w.clone(), Value::Date(pay.day)], money(pay.wage), "w"),
                          event("paid_every", vec![f.clone(), w.clone()], s(pay.frequency), "w")];
    events.extend(more);
    let (assumed, events): (Vec<Event>, Vec<Event>) = events.into_iter().partition(|e| e.is_assumption());
    let mut p = base_program();
    p.events = events;
    p.assumptions = assumed;
    let mut m = Model::new(Rc::new(p), None, Suppose::new());
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let mut args = vec![f, w, Value::Date(pay.day)];
    if pay.pred == "withheld" {
        args.push(s("income_tax"));
    }
    let cell = m.cell(pay.pred, &args);
    got(&mut m, cell, true)
}

fn withheld(more: Vec<Event>) -> Got {
    withheld_as(Pay::default(), more)
}

fn w4_at(pred: &str, value: Value, at: Date) -> Event {
    event(pred, vec![s("firm"), s("w"), Value::Date(at)], value, "w")
}

fn w4(pred: &str, value: Value) -> Event {
    w4_at(pred, value, date(2026, 1, 1))
}

fn new_at(status: &str, at: Date) -> Event {
    w4_at("w4", s(status), at)
}

fn new() -> Event {
    new_at("single", date(2026, 1, 1))
}

fn yes() -> Value {
    Value::Bool(true)
}

#[test]
fn no_form_is_single() {
    deep(|| {
        // 52,000 - 8,600 = 43,400;  1,240 + 12% of 23,500 = 4,060;  / 26
        assert_eq!(withheld(vec![]), is("$156.15"));
        assert_eq!(withheld(vec![new()]), is("$156.15"));
    })
}

#[test]
fn no_form_but_paid_before_2020() {
    deep(|| {
        // 52,000 less nothing;  1,240 + 12% of 32,100 = 5,092;  / 26
        let first = event("first_paid", vec![s("firm"), s("w")], day(2018, 5, 1), "w");
        assert_eq!(withheld(vec![first]), is("$195.85"));
    })
}

#[test]
fn steps_3_and_4() {
    deep(|| {
        // 52,000 + 5,200 - 2,600 - 8,600 = 46,000;  1,240 + 12% of 26,100 = 4,372;
        // / 26 = 168.1538;  less 2,200 / 26 = 84.6154;  plus 10
        assert_eq!(withheld(vec![new(), w4("w4_other_income", usd("5200")), w4("w4_deductions", usd("2600")),
                                 w4("w4_credits", usd("2200")), w4("w4_extra", usd("10"))]), is("$93.54"));
    })
}

#[test]
fn credits_cannot_go_below_zero_but_extra_still_counts() {
    deep(|| {
        assert_eq!(withheld(vec![new(), w4("w4_credits", usd("99000")), w4("w4_extra", usd("10"))]), is("$10.00"));
    })
}

#[test]
fn latest_form_counts_from_its_date() {
    deep(|| {
        // joint: 52,000 - 12,900 = 39,100;  10% of 19,800 = 1,980;  / 26
        let forms = || vec![new(), new_at("joint", date(2026, 3, 1))];
        assert_eq!(withheld(forms()), is("$76.15"));
        assert_eq!(withheld_as(Pay { day: date(2026, 2, 20), ..Pay::default() }, forms()), is("$156.15"));
        // entries on the form that was replaced do not carry over
        let mut more = forms();
        more.push(w4("w4_extra", usd("50")));
        assert_eq!(withheld(more), is("$76.15"));
    })
}

#[test]
fn new_form_replaces_old() {
    deep(|| {
        let old = w4_at("old_w4", s("married"), date(2019, 1, 1));
        assert_eq!(withheld(vec![old, new()]), is("$156.15"));
    })
}

#[test]
fn married_at_single_rate() {
    deep(|| {
        // 52,000 - 4,300 = 47,700;  1,240 + 12% of 27,800 = 4,576;  / 26 = 176;  plus 5
        assert_eq!(withheld(vec![w4_at("old_w4", s("married_at_single_rate"), date(2019, 1, 1)),
                                 w4_at("old_w4_allowances", int(1), date(2019, 1, 1)),
                                 w4_at("old_w4_extra", usd("5"), date(2019, 1, 1))]), is("$181.00"));
    })
}

#[test]
fn exempt() {
    deep(|| {
        assert_eq!(withheld(vec![new(), w4("w4_exempt", yes())]), Got::Nothing);
    })
}

#[test]
fn other_years_are_a_gap_and_not_zero() {
    deep(|| {
        assert_eq!(withheld_as(Pay { day: date(2027, 3, 5), ..Pay::default() }, vec![]), on(&["gap"]));
    })
}

#[test]
fn unknown_pay_period_is_a_gap() {
    deep(|| {
        assert_eq!(withheld_as(Pay { frequency: "fortnightly", ..Pay::default() }, vec![]), on(&["gap"]));
    })
}

#[test]
fn a_later_form_takes_effect_by_the_30th_day() {       // 31.3402(f)(3)-1(b)
    deep(|| {
        let forms = vec![new(), new_at("joint", date(2026, 4, 1)),
                         w4_at("w4_furnished", day(2026, 1, 20), date(2026, 4, 1))];
        assert_eq!(withheld(forms), is("$76.15"));       // in effect from 19 February
    })
}

#[test]
fn exemption_lapses_after_15_february() {              // 31.3402(f)(4)-1(b)
    deep(|| {
        let claim = || vec![new_at("single", date(2025, 6, 1)), w4_at("w4_exempt", yes(), date(2025, 6, 1))];
        assert_eq!(withheld_as(Pay { day: date(2026, 2, 13), ..Pay::default() }, claim()), Got::Nothing);
        assert_eq!(withheld_as(Pay { day: date(2026, 2, 27), ..Pay::default() }, claim()), is("$156.15"));
    })
}

fn supplemental(amount: i64, more: Vec<Event>) -> Got {
    let bonus = event("supplemental", vec![s("firm"), s("w"), Value::Date(pay_day()), s("bonus")],
                      money(Num::int(amount)), "w");
    let mut events = vec![new(), bonus];
    events.extend(more);
    withheld_as(Pay { wage: Num::int(2000 + amount), pred: "withheld", ..Pay::default() }, events)
}

fn flat_rate_elected() -> Vec<Event> {
    vec![fact("flat_rate_elected", vec![s("firm"), int(2026)]),
         fact("regular_withheld", vec![s("firm"), s("w"), int(2026)])]
}

#[test]
fn supplemental_aggregated() {                         // 31.3402(g)-1(a)(6)
    deep(|| {
        // 3,000 every two weeks: 78,000 - 8,600 = 69,400; 5,800 + 22% of 11,500 = 8,330; / 26
        assert_eq!(supplemental(1000, vec![]), is("$320.38"));
    })
}

#[test]
fn supplemental_at_the_flat_rate() {                   // (a)(7)
    deep(|| {
        assert_eq!(supplemental(1000, flat_rate_elected()), is("$376.15"));     // 156.15 + 220
        assert_eq!(supplemental(1000, flat_rate_elected()[..1].to_vec()), is("$320.38"));  // nothing withheld before
    })
}

#[test]
fn over_a_million() {                                  // (a)(2): 37% on the excess
    deep(|| {
        assert_eq!(supplemental(1_000_100, flat_rate_elected()), is("$220,193.15"));   // 156.15 + 220,000 + 37
    })
}

#[test]
fn excluded_from_wages() {                             // 3401(a)(12)
    deep(|| {
        let excluded = event("income_tax_excluded", vec![s("firm"), s("w"), Value::Date(pay_day()), s("k"),
                                                         s("elective_deferral")], usd("200"), "w");
        // 1,800: 46,800 - 8,600 = 38,200; 1,240 + 12% of 18,300 = 3,436; / 26
        assert_eq!(withheld(vec![excluded]), is("$132.15"));
    })
}

#[test]
fn other_methods_are_an_open_issue() {
    deep(|| {
        assert_eq!(withheld(vec![event("withholding_method", vec![s("firm"), s("w")], s("wage_bracket"), "firm")]),
                   on(&["gap"]));
    })
}

#[test]
fn nonresident_alien_in_the_publication() {
    deep(|| {
        // Page 7: $31, by the bracket table. $526.90 * 52 - 4,300 = 23,098.80;
        // 1,240 + 12% of 3,198.80 = 1,623.856;  / 52 = 31.23
        let mut alien = event("alien", vec![s("w"), int(2026)], yes(), "self");
        alien.attested = vec![(s("w"), String::new())];      // and so, never present, a nonresident alien
        let old = vec![w4_at("old_w4", s("single"), date(2019, 1, 1)),
                       w4_at("old_w4_allowances", int(1), date(2019, 1, 1))];
        let weekly = || Pay { wage: Num::int(300), frequency: "weekly", ..Pay::default() };
        let mut events = vec![alien.clone()];
        events.extend(old.clone());
        assert_eq!(withheld_as(weekly(), events), is("$31.23"));
        let mut india = event("student_from_india", vec![s("w"), int(2026)], yes(), "self");
        india.attested = vec![(s("w"), String::new())];
        // 15,600 - 4,300 = 11,300;  10% of 3,800 = 380;  / 52
        let mut events = vec![alien, india];
        events.extend(old);
        assert_eq!(withheld_as(weekly(), events), is("$7.31"));
    })
}
