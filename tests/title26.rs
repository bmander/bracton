//! Title 26, section 1: what it works out, against examples worked by hand and tables the IRS published.
//!
//! The arithmetic of subsections (g) and (h) is tried on the tables printed for 1993, though for 1993
//! itself the tax of one with a capital gain or a child's unearned income is left an open issue (the
//! text then in force was not this edition's). The amount under section 63(c)(5)(A) is assumed to be
//! $600 for 1993, and is $1,100 for 2019 (Rev. Proc. 2018-57, section 3.02).

mod common;
mod support;

use bracton::engine::{Model, Suppose};
use bracton::lang;
use bracton::num::Num;
use bracton::values::{Period, Value};
use bracton::text::grouped;
use common::*;
use support::names;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

fn title26() -> PathBuf {
    root().join("rules").join("title26")
}

fn sec1() -> PathBuf {
    title26().join("sec1.brac")
}

const STUBS: [&str; 4] = ["itemized_deductions", "exemptions_151",
                          "deduction_170p", "deductions_allowed"];       // law not encoded: assumed, not attested

/// An event, and who attests it.
type Ev = (String, String);

fn ev(who: &str, text: &str) -> Vec<Ev> {
    vec![(who.to_string(), text.to_string())]
}

/// Events, and lists of them, as one list.
macro_rules! events {
    ($($x:expr),* $(,)?) => {{
        let mut all: Vec<Ev> = vec![];
        $( all.extend($x); )*
        all
    }};
}

/// What makes an individual's taxable income come to the amount, under section 63: an itemizer
/// with no itemized deductions, whose adjusted gross income is that amount; in 2018, one who does
/// not itemize, single, whose adjusted gross income is that amount and the standard deduction.
fn income(who: &str, amount: &str, year: i32) -> Vec<Ev> {
    // from 2018 through 2025 section 199A works out its deduction: nothing, without a business
    let other = if (2018..=2025).contains(&year) {
        vec![]
    } else {
        ev(who, &format!("exemptions_151({who}, {year}) = $0"))
    };
    if year == 2018 {
        let agi = grouped(&(amount.replace(',', "").parse::<i64>().unwrap() + 12000).to_string());
        return events![ev(who, &format!("income_item({who}, {year}, compensation, wages) = ${agi}")), other];
    }
    events![ev(who, &format!("itemizes({who}, {year})")),
            ev(who, &format!("income_item({who}, {year}, compensation, wages) = ${amount}")),
            ev(who, &format!("itemized_deductions({who}, {year}) = $0")), other]
}

fn assumed() -> String {
    format!("public assumed
use \"{}\"
table limit \"for these tests\"
    dependent_limit(Year) = Amount
    row 1993 $600
    row 2019 $1,100
", sec1().display())
}

/// A directory of the test's own, and the ledgers it writes there.
struct Section1 {
    files: Files,
}

impl Section1 {
    fn new() -> Section1 {
        Section1 { files: Files::new() }
    }

    /// A ledger that uses what `using` says, each event of a stub assumed and the others attested on a day.
    fn ledger(&self, using: &str, stubs: &[&str], on: &str, events: &[Ev]) -> Model {
        let mut text = format!("ledger books\nuse \"{}\"\n", using);
        for (who, e) in events {
            if stubs.contains(&e.split('(').next().unwrap()) {
                text += &format!("assume {}\n", e);
            } else {
                text += &format!("event {} on {} attested by {}\n", e, on, who);
            }
        }
        let path = self.files.write("ledger.brac", &text);
        Model::new(Rc::new(lang::load(&path, None).unwrap_or_else(|e| panic!("{}", e))), None, Suppose::new())
    }

    fn run_model(&self, events: &[Ev]) -> Model {
        self.files.write("assumed.brac", &assumed());
        self.ledger("assumed.brac", &STUBS, "2020-04-15", events)
    }
}

fn run_model(events: &[Ev]) -> Model {
    Section1::new().run_model(events)
}

fn of_more(m: &mut Model, pred: &str, who: &str, year: i64, more: &[Value]) -> Holds {
    let mut args = vec![Value::sym(who), Value::int(year)];
    args.extend(more.iter().cloned());
    value(m, pred, &args)
}

fn of(m: &mut Model, pred: &str, who: &str, year: i64) -> Holds {
    of_more(m, pred, who, year, &[])
}

fn single(who: &str, income: &str, year: i32) -> Vec<Ev> {
    events![ev(who, &format!("individual({who})")), self::income(who, income, year)]
}

fn issues(m: &mut Model, who: &str, year: i64) -> BTreeSet<String> {
    let cell = m.cell("tax_imposed", &[Value::sym(who), Value::int(year)]).unwrap();
    m.cell_issues(&cell).iter().map(|i| i.kind.to_string()).collect()
}

/// A price index steady at a value over the twelve months that end with August of a year.
fn index(name: &str, year: i32, value: &str) -> Vec<Ev> {
    (1..=12).map(|month| {
        let y = if month > 8 { year - 1 } else { year };
        if name == "consumer_price_index" {
            ("department_of_labor".to_string(), format!("{name}({y}-{month:02}) = {value}"))
        } else {
            // the chained index as published the September after: the day 1(f)(6)(A) takes the values as of
            ("bureau_of_labor_statistics".to_string(), format!("{name}({y}-{month:02}, {year}-09-14) = {value}"))
        }
    }).collect()
}

fn d(amount: &str) -> Holds {
    Holds::Value(usd(amount))
}

fn h(v: Value) -> Holds {
    Holds::Value(v)
}

const UNDECIDED: Holds = Holds::Undecided;
const NOTHING: Holds = Holds::Nothing;

fn parks(year: i32) -> Vec<Ev> {
    events![ev("the_parks", &format!("spouse_at_close(the_parks, {year})")),
            ev("the_parks", &format!("joint_return(the_parks, {year})")),
            income("the_parks", "100,000", year)]
}

fn child_of(who: &str, age: i32, unearned: &str, income: &str, parent: &str, year: i32) -> Vec<Ev> {
    events![ev(who, &format!("individual({who})")), ev(who, &format!("born({who}) = {}-06-15", year - age)),
            ev(who, &format!("parent_alive_at_close({who}, {year})")), ev(who, &format!("parent({who}, {parent})")),
            ev(who, &format!("income_not_from_earnings({who}, {year}) = ${unearned}")),
            self::income(who, income, year)]
}

fn child(who: &str, age: i32, unearned: &str, income: &str) -> Vec<Ev> {
    child_of(who, age, unearned, income, "the_parks", 1993)
}

mod capital_gains {
    use super::*;

    #[test]
    fn fifteen_percent() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "100,000", 1993), ev("ana", "net_capital_gain_1222(ana, 1993) = $40,000")]);
            assert_eq!(of_more(&mut m, "figured_on", "ana", 1993, &[s("at_ordinary_rates")]), d("60000"));
            assert_eq!(of(&mut m, "at_0_percent", "ana", 1993), d("0"));
            assert_eq!(of(&mut m, "at_15_percent", "ana", 1993), d("40000"));
            assert_eq!(of_more(&mut m, "tax_at_rates", "ana", 1993, &[s("taxable_income")]), d("26522"));
            assert_eq!(of(&mut m, "tax_before_g", "ana", 1993), d("20122"));
            // what is not stated is nothing, and the proof says so
            let args = [s("ana"), int(1993)];
            let c = m.cell("tax_before_g", &args).unwrap();
            let w = m.winner(&c).unwrap();
            bracton::proof::verify(&mut m, w).unwrap();
            let lines = bracton::proof::render(&mut m, bracton::proof::Of::Inst(w));
            assert!(lines.iter().any(|l| l.trim() == "qualified_dividend_income(ana, 1993) = $0.00    [nothing stated: the value otherwise]"),
                    "{:#?}", lines);
        })
    }

    #[test]
    fn dividends_under_the_lowest_bracket_at_nothing() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "30,000", 1993), ev("ana", "qualified_dividend_income(ana, 1993) = $20,000")]);
            assert_eq!(of(&mut m, "net_capital_gain", "ana", 1993), d("20000"));
            assert_eq!(of(&mut m, "at_0_percent", "ana", 1993), d("12100"));
            assert_eq!(of(&mut m, "at_15_percent", "ana", 1993), d("7900"));
            assert_eq!(of(&mut m, "tax_before_g", "ana", 1993), d("2685"));
        })
    }

    #[test]
    fn every_rate() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "400,000", 1993),
                                           ev("ana", "net_capital_gain_1222(ana, 1993) = $200,000"),
                                           ev("ana", "gain_from_depreciation(ana, 1993) = $30,000"),
                                           ev("ana", "collectibles_gain(ana, 1993) = $20,000")]);
            assert_eq!(of(&mut m, "rate_28_gain", "ana", 1993), d("20000"));
            assert_eq!(of(&mut m, "adjusted_net_capital_gain", "ana", 1993), d("150000"));
            let got: Vec<Holds> = [0, 15, 20, 25, 28].iter()
                .map(|r| of(&mut m, &format!("at_{}_percent", r), "ana", 1993)).collect();
            assert_eq!(got, [d("0"), d("50000"), d("100000"), d("30000"), d("20000")]);
            assert_eq!(of(&mut m, "tax_before_g", "ana", 1993), d("102372"));
        })
    }

    #[test]
    fn what_the_definitions_work_out() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "400,000", 1993),
                                           ev("ana", "gain_excludable_but_for_limit(ana, 1993) = $50,000"),
                                           ev("ana", "gain_excluded_1202(ana, 1993) = $25,000"),
                                           ev("ana", "collectibles_gain(ana, 1993) = $5,000"),
                                           ev("ana", "collectibles_loss(ana, 1993) = $12,000"),
                                           ev("ana", "net_short_term_capital_loss(ana, 1993) = $30,000"),
                                           ev("ana", "gain_from_depreciation(ana, 1993) = $40,000")]);
            assert_eq!(of(&mut m, "section_1202_gain", "ana", 1993), d("25000"));
            assert_eq!(of(&mut m, "rate_28_gain", "ana", 1993), d("0"));           // 30,000 of gains, 42,000 of losses
            assert_eq!(of(&mut m, "unrecaptured_1250_gain", "ana", 1993), d("28000"));    // 40,000 less the 12,000 left
        })
    }

    #[test]
    fn what_is_counted_as_investment_income_is_not_gain() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "100,000", 1993), ev("ana", "net_capital_gain_1222(ana, 1993) = $40,000"),
                                           ev("ana", "gain_as_investment_income(ana, 1993) = $50,000")]);
            assert_eq!(of(&mut m, "net_capital_gain", "ana", 1993), d("0"));
            assert_eq!(of(&mut m, "tax_before_g", "ana", 1993), d("26522"));
            assert_eq!(of(&mut m, "tax_imposed", "ana", 1993), d("26522"));
        })
    }
}

mod children {
    use super::*;

    #[test]
    fn one_child() {
        deep(|| {
            let mut m = run_model(&events![parks(1993), child("kid", 12, "5,000", "4,400")]);
            assert_eq!(of(&mut m, "net_unearned_income", "kid", 1993), d("3800"));
            assert_eq!(of(&mut m, "allocable_parental_tax", "the_parks", 1993), d("1178"));
            assert_eq!(of(&mut m, "tax_before_g", "kid", 1993), d("660"));
            assert_eq!(of(&mut m, "tax_after_g", "kid", 1993), d("1268"));
            assert_eq!(of(&mut m, "tax_as_figured", "kid", 1993), d("1268"));
            assert_eq!(of(&mut m, "tax_as_figured", "the_parks", 1993), d("23528.50"));
        })
    }

    #[test]
    fn two_children_share_by_their_income() {
        deep(|| {
            let mut m = run_model(&events![parks(1993), child("kid", 12, "5,000", "4,400"), child("sis", 16, "2,200", "1,600")]);
            assert_eq!(of(&mut m, "allocable_parental_tax", "the_parks", 1993), d("1488"));
            assert_eq!(of(&mut m, "childs_share", "kid", 1993), d("1178"));
            assert_eq!(of(&mut m, "childs_share", "sis", 1993), d("310"));
            assert_eq!(of(&mut m, "tax_after_g", "sis", 1993), d("400"));
        })
    }

    #[test]
    fn who_is_such_a_child() {
        deep(|| {
            let studied = |months: u32| -> Vec<Ev> {
                (1..=months).flat_map(|m| ev("kid", &format!("full_time_student(kid, kid, 1993, {m})"))).collect()
            };
            let older = |earned: &str, age: i32, months: u32| events![
                child("kid", age, "5,000", "4,400"), studied(months),
                ev("kid", &format!("earned_income(kid, 1993) = ${earned}")), ev("kid", "support(kid, 1993) = $10,000")];
            let after_g = |events: Vec<Ev>| of(&mut run_model(&events![parks(1993), events]), "tax_after_g", "kid", 1993);
            assert_eq!(after_g(older("5,000", 20, 5)), d("1268"));
            assert_eq!(after_g(older("5,001", 20, 5)), d("660"));
            // 152(c)(3): 18 at the close of the year, a student or not; over 18, a student (five months
            // of full-time study, 152(f)(2)) not yet 24
            assert_eq!(after_g(older("5,000", 18, 0)), d("1268"));
            assert_eq!(after_g(older("5,000", 20, 4)), d("660"));
            assert_eq!(after_g(older("5,000", 23, 5)), d("1268"));
            assert_eq!(after_g(older("5,000", 24, 5)), d("660"));
            let orphan: Vec<Ev> = child("kid", 12, "5,000", "4,400").into_iter().filter(|e| !e.1.contains("alive")).collect();
            assert_eq!(after_g(orphan), d("660"));
        })
    }

    #[test]
    fn which_parent() {
        deep(|| {
            let apart = events![ev("ma", "spouse_at_close(ma, 1993)"), income("ma", "60,000", 1993),
                                ev("pa", "spouse_at_close(pa, 1993)"), income("pa", "40,000", 1993),
                                ev("kid", "parent(kid, pa)")];
            let mut m = run_model(&events![apart, child_of("kid", 12, "5,000", "4,400", "ma", 1993)]);
            assert_eq!(of(&mut m, "parent_under_g", "kid", 1993), h(s("ma")));
            let single = events![ev("ma", "individual(ma)"), income("ma", "60,000", 1993),
                                 ev("kid", "custodial_parent(kid, 1993) = ma")];
            let mut m = run_model(&events![single, child_of("kid", 12, "5,000", "4,400", "ma", 1993)]);
            assert_eq!(of(&mut m, "parent_under_g", "kid", 1993), h(s("ma")));
            // $60,000 is in the 31 percent bracket of table (c): 31 percent of $3,800, plus $90
            assert_eq!(of(&mut m, "tax_after_g", "kid", 1993), d("1268"));
        })
    }

    #[test]
    fn the_parents_election() {
        deep(|| {
            let zed = events![ev("zed", "born(zed) = 1983-06-15"), ev("zed", "parent_alive_at_close(zed, 1993)"),
                              ev("zed", "parent(zed, the_parks)"), ev("zed", "only_interest_and_dividends(zed, 1993)"),
                              ev("zed", "income_item(zed, 1993, interest, savings) = $2,000"),
                              ev("the_parks", "elects_for(the_parks, zed, 1993)")];
            let mut m = run_model(&events![parks(1993), zed.clone()]);
            assert_eq!(of(&mut m, "on_return_of", "zed", 1993), h(s("the_parks")));
            assert_eq!(of(&mut m, "tax_as_figured", "the_parks", 1993), d("23588.50"));
            let mut m = run_model(&events![parks(1993), zed.clone(), ev("zed", "paid_or_withheld_in_own_name(zed, 1993)")]);
            assert_eq!(of(&mut m, "tax_as_figured", "the_parks", 1993), d("23528.50"));
            let without: Vec<Ev> = zed.into_iter().filter(|e| !e.1.contains("income_item")).collect();
            let mut m = run_model(&events![parks(1993), without, ev("zed", "income_item(zed, 1993, interest, savings) = $6,000")]);
            assert_eq!(of(&mut m, "on_return_of", "zed", 1993), NOTHING);
        })
    }

    #[test]
    fn a_gain_with_a_childs_income_is_an_open_issue() {
        deep(|| {
            let mut m = run_model(&events![parks(1993), child("kid", 12, "5,000", "4,400"),
                                           ev("kid", "qualified_dividend_income(kid, 1993) = $1,000")]);
            assert_eq!(of(&mut m, "tax_after_g", "kid", 1993), UNDECIDED);
        })
    }
}

mod what_is_settled {
    use super::*;

    #[test]
    fn only_1993_plainly() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "20,000", 1993), single("ana", "20,000", 2024),
                                           single("ben", "100,000", 1993), ev("ben", "net_capital_gain_1222(ben, 1993) = $40,000"),
                                           parks(1993), child("kid", 12, "5,000", "4,400")]);
            assert_eq!(of(&mut m, "tax_imposed", "ana", 1993), d("3000"));
            assert_eq!(of(&mut m, "tax_imposed", "the_parks", 1993), d("23528.50"));
            // 2024 without the price indexes on record; a gain and a child's income under the text of 1993
            for (who, year) in [("ana", 2024), ("ben", 1993), ("kid", 1993)] {
                assert_eq!(of(&mut m, "tax_imposed", who, year), UNDECIDED, "{}", who);
                assert_eq!(issues(&mut m, who, year), names(&["gap"]));
            }
        })
    }

    #[test]
    fn facts_that_cannot_both_be_so() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "20,000", 1993), ev("ana", "spouse_at_close(ana, 1993)"),
                                           ev("ana", "joint_return(ana, 1993)"), ev("ana", "estate(ana)")]);
            assert_eq!(of(&mut m, "table_for", "ana", 1993), UNDECIDED);
        })
    }
}

/// The tables printed in (a) to (e) and in (j)(2) give an amount of tax at the foot of each bracket;
/// the tax is worked out as each rate on its part of the amount, and comes to the same there.
mod printed_tables {
    use super::*;
    use bracton::proof::{render, verify, Of};

    /// One whose taxable income for the year is the amount, figured on the table.
    fn on_table(who: &str, table: &str, amount: &str, year: i32) -> Vec<Ev> {
        match table {
            "a" if year == 2018 => {
                let agi = grouped(&(amount.replace(',', "").parse::<i64>().unwrap() + 24000).to_string());
                events![ev(who, &format!("spouse_at_close({who}, {year})")), ev(who, &format!("joint_return({who}, {year})")),
                        ev(who, &format!("income_item({who}, {year}, compensation, wages) = ${agi}"))]
            }
            "a" => events![ev(who, &format!("spouse_at_close({who}, {year})")), ev(who, &format!("joint_return({who}, {year})")),
                           income(who, amount, year)],
            "c" => single(who, amount, year),
            "d" => events![ev(who, &format!("spouse_at_close({who}, {year})")), income(who, amount, year)],
            _ => events![ev(who, &format!("estate({who})")), ev(who, &format!("not individual({who})")),
                         ev(who, &format!("income_item({who}, {year}, interest, savings) = ${amount}")),
                         ev(who, &format!("deductions_allowed({who}, {year}) = $0"))],
        }
    }

    fn feet(year: i32) -> Vec<(String, i64, String)> {
        let mut m = run_model(&[]);
        let mut out = vec![];
        for table in ["a", "c", "d", "e"] {
            for n in 1.. {
                match value(&mut m, "bracket_min", &[int(year as i64), s(table), int(n)]) {
                    Holds::Value(v) => out.push((table.to_string(), n,
                        v.to_string().trim_start_matches('$').trim_end_matches(".00").to_string())),
                    _ => break,
                }
            }
        }
        out
    }

    #[test]
    fn the_tax_at_the_foot_of_each_bracket() {
        deep(|| {
            for year in [1993, 2018] {
                let feet = feet(year);
                assert_eq!(feet.len(), if year == 1993 { 20 } else { 25 });
                let who = |table: &str, n: i64| format!("{table}{n}");
                let all: Vec<Ev> = feet.iter().flat_map(|(table, n, foot)| on_table(&who(table, *n), table, foot, year)).collect();
                let mut m = run_model(&all);
                for (table, n, foot) in &feet {
                    let who = who(table, *n);
                    assert_eq!(of(&mut m, "taxable_income", &who, year as i64), d(&foot.replace(',', "")), "{}", who);
                    let base = value(&mut m, "bracket_base", &[int(year as i64), s(table), int(*n)]);
                    assert!(matches!(base, Holds::Value(_)), "{} {}", who, year);
                    assert_eq!(of_more(&mut m, "tax_at_rates", &who, year as i64, &[s("taxable_income")]), base,
                               "{} {}", who, year);
                }
            }
        })
    }

    #[test]
    fn each_rate_on_its_part() {
        deep(|| {
            // $20,165, plus 31% of the excess over $89,150
            let mut m = run_model(&parks(1993));
            let args = [s("the_parks"), int(1993), s("taxable_income")];
            assert_eq!(value(&mut m, "tax_at_rates", &args), d("23528.50"));
            let c = m.cell("tax_at_rates", &args).unwrap();
            let w = m.winner(&c).unwrap();
            verify(&mut m, w).unwrap();
            let parts: Vec<String> = render(&mut m, Of::Inst(w)).iter().map(|l| l.trim().to_string())
                .filter(|l| l.contains(" above ")).collect();
            assert_eq!(parts, ["$36,900.00 above $0.00 at 0.15 = $5,535.00",
                               "$52,250.00 above $36,900.00 at 0.28 = $14,630.00",
                               "$10,850.00 above $89,150.00 at 0.31 = $3,363.50"]);
        })
    }
}

/// The tables for 2019, against those the IRS published in Rev. Proc. 2018-57, sections 3.01 and
/// 3.03. The index numbers are made up to give an adjustment of 2.061 percent, in the narrow range
/// that yields every one of the published amounts.
mod tables_2019 {
    use super::*;

    const PUBLISHED: [(&str, &[&str], &[&str]); 5] = [
        ("a", &["0", "19400", "78950", "168400", "321450", "408200", "612350"],
              &["0", "1940", "9086", "28765", "65497", "93257", "164709.50"]),
        ("b", &["0", "13850", "52850", "84200", "160700", "204100", "510300"],
              &["0", "1385", "6065", "12962", "31322", "45210", "152380"]),
        ("c", &["0", "9700", "39475", "84200", "160725", "204100", "510300"],
              &["0", "970", "4543", "14382.50", "32748.50", "46628.50", "153798.50"]),
        ("d", &["0", "9700", "39475", "84200", "160725", "204100", "306175"],
              &["0", "970", "4543", "14382.50", "32748.50", "46628.50", "82354.75"]),
        ("e", &["0", "2600", "9300", "12750"], &["0", "260", "1868", "3075.50"])];
    const MAXIMUM: [(&str, [(&str, i64); 5]); 2] = [
        ("zero", [("a", 78750), ("b", 52750), ("c", 39375), ("d", 39375), ("e", 2650)]),
        ("fifteen", [("a", 488850), ("b", 461700), ("c", 434550), ("d", 244425), ("e", 12950)])];

    fn set_up() -> Model {
        let indexes = events![index("chained_consumer_price_index", 2017, "100"),
                              index("chained_consumer_price_index", 2018, "102.061")];
        run_model(&events![indexes, parks(2019), child_of("kid", 12, "5,000", "3,900", "the_parks", 2019),
                           child_of("sis", 12, "5,000", "3,900", "the_parks", 2019), ev("sis", "elects_repeal_for(sis, 2019)")])
    }

    #[test]
    fn the_tables() {
        deep(|| {
            let mut m = set_up();
            assert_eq!(value(&mut m, "cost_of_living_adjustment", &[int(2019), int(2017)]), h(Value::Num(Num::ratio(2061, 100000))));
            for (table, starts, bases) in PUBLISHED {
                let mut got = |pred: &str| -> Vec<Holds> {
                    (1..=starts.len() as i64).map(|n| value(&mut m, pred, &[int(2019), s(table), int(n)])).collect()
                };
                let want = |xs: &[&str]| -> Vec<Holds> { xs.iter().map(|x| d(x)).collect() };
                assert_eq!(got("bracket_min"), want(starts), "{}", table);
                assert_eq!(got("bracket_base"), want(bases), "{}", table);
                assert_eq!(value(&mut m, "bracket_min", &[int(2019), s(table), int(starts.len() as i64 + 1)]), NOTHING);
            }
        })
    }

    #[test]
    fn the_capital_gains_amounts() {
        deep(|| {
            let mut m = set_up();
            for (kind, amounts) in MAXIMUM {
                for (table, amount) in amounts {
                    assert_eq!(value(&mut m, "maximum_amount", &[int(2019), s(kind), s(table)]),
                               h(usd(&amount.to_string())), "{} {}", kind, table);
                }
            }
        })
    }

    #[test]
    fn the_tax_is_decided() {
        deep(|| {
            // $9,086, plus 22% of the excess over $78,950
            assert_eq!(of(&mut set_up(), "tax_imposed", "the_parks", 2019), d("13717"));
        })
    }

    #[test]
    fn a_child_in_2019_only_where_the_repeal_is_elected() {
        deep(|| {
            let mut m = set_up();
            // 22 percent of $2,800 as the parents', and 10 percent of the $1,100 left
            assert_eq!(of(&mut m, "tax_as_figured", "kid", 2019), d("726"));
            assert_eq!(of(&mut m, "tax_imposed", "sis", 2019), d("726"));
            assert_eq!(of(&mut m, "tax_imposed", "kid", 2019), UNDECIDED);
            assert_eq!(issues(&mut m, "kid", 2019), names(&["gap"]));
        })
    }
}

/// The standard deduction, against the amounts the IRS published for 2018 (Rev. Proc. 2018-18),
/// 2019 (Rev. Proc. 2018-57) and 2021 (Rev. Proc. 2020-45). The index numbers are made up to give
/// them: the C-CPI-U at 98, 100, 102.061 and 104.7 for 2016, 2017, 2018 and 2020; the CPI at 113,
/// 161 and 240 for 1987, 1997 and 2016.
mod section_63 {
    use super::*;

    const PUBLISHED: [(i64, [(&str, i64); 6]); 3] = [
        (2018, [("c2b", 18000), ("c2c", 12000), ("c5a", 1050), ("c5b", 350), ("f1", 1300), ("f3", 1600)]),
        (2019, [("c2b", 18350), ("c2c", 12200), ("c5a", 1100), ("c5b", 350), ("f1", 1300), ("f3", 1650)]),
        (2021, [("c2b", 18800), ("c2c", 12550), ("c5a", 1100), ("c5b", 350), ("f1", 1350), ("f3", 1700)])];

    fn indexes() -> Vec<Ev> {
        events![index("chained_consumer_price_index", 2016, "98"),
                index("chained_consumer_price_index", 2017, "100"),
                index("chained_consumer_price_index", 2018, "102.061"),
                index("chained_consumer_price_index", 2020, "104.7"),
                index("consumer_price_index", 1987, "113"), index("consumer_price_index", 1997, "161"),
                index("consumer_price_index", 2016, "240")]
    }

    fn person(who: &str, agi: &str, year: i32, more: &[&str]) -> Vec<Ev> {
        events![ev(who, &format!("individual({who})")), ev(who, &format!("income_item({who}, {year}, compensation, wages) = ${agi}")),
                more.iter().flat_map(|e| ev(who, e)).collect::<Vec<Ev>>()]
    }

    fn standard(events: Vec<Ev>, who: &str) -> Holds {
        of(&mut run_model(&events![indexes(), events]), "standard_deduction", who, 2019)
    }

    #[test]
    fn the_amounts() {
        deep(|| {
            let mut m = run_model(&indexes());
            for (year, amounts) in PUBLISHED {
                for (which, amount) in amounts {
                    assert_eq!(value(&mut m, "amount_63", &[int(year), s(which)]), h(usd(&amount.to_string())), "{} {}", year, which);
                }
            }
            assert_eq!(value(&mut m, "dependent_limit", &[int(2018)]), d("1050"));      // what section 1(g) uses
        })
    }

    #[test]
    fn the_basic_standard_deduction() {
        deep(|| {
            let mut m = run_model(&events![indexes(), person("ana", "50,000", 2019, &[]), person("ana", "50,000", 2021, &[]),
                                           ev("the_parks", "spouse_at_close(the_parks, 2019)"), ev("the_parks", "joint_return(the_parks, 2019)"),
                                           ev("the_parks", "income_item(the_parks, 2019, compensation, wages) = $100,000"),
                                           after_section_1::home(),
                                           ev("ana", "income_item(ana, 2018, compensation, wages) = $50,000")]);
            assert_eq!(of(&mut m, "standard_deduction", "ana", 2019), d("12200"));
            assert_eq!(of(&mut m, "taxable_income", "ana", 2019), d("37800"));
            assert_eq!(of(&mut m, "standard_deduction", "the_parks", 2019), d("24400"));
            assert_eq!(of(&mut m, "standard_deduction", "ana", 2018), d("18000"));    // the head of a household
        })
    }

    #[test]
    fn the_aged_and_the_blind() {
        deep(|| {
            // 65 on the last day of the year, and so 65 before its close; and, as the Service reckons it,
            // 65 the day before a birthday on the day after; not 65 the day after that
            assert_eq!(standard(person("ana", "50,000", 2019, &["born(ana) = 1954-12-31"]), "ana"), d("13850"));
            assert_eq!(standard(person("ana", "50,000", 2019, &["born(ana) = 1955-01-01"]), "ana"), d("13850"));
            assert_eq!(standard(person("ana", "50,000", 2019, &["born(ana) = 1955-01-02"]), "ana"), d("12200"));
            // blind by acuity of 20/200, or by a field of 20 degrees; not by 20/190 and 21 degrees
            let cases: [(&[&str], &str); 4] = [
                (&["visual_acuity(ana, ana, 2019) = 200"], "13850"), (&["visual_field(ana, ana, 2019) = 20"], "13850"),
                (&["visual_acuity(ana, ana, 2019) = 190", "visual_field(ana, ana, 2019) = 21"], "12200"),
                (&["born(ana) = 1950-03-01", "visual_field(ana, ana, 2019) = 10"], "15500")];
            for (facts, amount) in cases {
                assert_eq!(standard(person("ana", "50,000", 2019, facts), "ana"), d(amount), "{:?}", facts);
            }
            // a joint return: each spouse for himself, at the married amount: three of $1,300
            let couple = events![ev("the_olds", "spouse_at_close(the_olds, 2019)"), ev("the_olds", "joint_return(the_olds, 2019)"),
                                 ev("the_olds", "spouse_on_return(the_olds, gramps, 2019)"),
                                 ev("the_olds", "spouse_on_return(the_olds, gran, 2019)"),
                                 ev("gramps", "born(gramps) = 1940-01-01"), ev("gran", "born(gran) = 1945-01-01"),
                                 ev("the_olds", "visual_acuity(the_olds, gran, 2019) = 400"),
                                 ev("the_olds", "income_item(the_olds, 2019, compensation, wages) = $50,000")];
            assert_eq!(standard(couple, "the_olds"), d("28300"));
            // filing apart: the spouse counts only where section 151(b) allows an exemption for the spouse
            let apart = events![ev("mo", "spouse_at_close(mo, 2019)"), ev("mo", "income_item(mo, 2019, compensation, wages) = $50,000"),
                                ev("pat", "born(pat) = 1950-01-01")];
            assert_eq!(standard(apart.clone(), "mo"), d("12200"));
            assert_eq!(standard(events![apart, ev("mo", "spouse_exemption_151b(mo, pat, 2019)")], "mo"), d("13500"));
        })
    }

    #[test]
    fn a_dependent() {
        deep(|| {
            let dependent = |earned: Option<&str>| {
                let more: Vec<String> = earned.map(|e| format!("earned_income(kid, 2019) = ${e}")).into_iter().collect();
                let more: Vec<&str> = more.iter().map(|m| m.as_str()).collect();
                events![person("kid", "20,000", 2019, &more),
                        ev("kid", "born(kid) = 2003-06-15"), ev("par", "relationship_152(par, kid) = :son_or_daughter"),
                        ev("par", "nights_with(par, kid, 2019) = 365")]      // a child of 16, living with a parent
            };
            assert_eq!(standard(dependent(None), "kid"), d("1100"));
            assert_eq!(standard(dependent(Some("3,000")), "kid"), d("3350"));
            assert_eq!(standard(dependent(Some("20,000")), "kid"), d("12200"));     // not more than the basic
        })
    }

    #[test]
    fn deduction_170p_in_2021_only_for_one_who_does_not_itemize() {
        deep(|| {
            let mut m = run_model(&events![indexes(), person("ana", "50,000", 2021, &["deduction_170p(ana, 2021) = $300"]),
                                           person("ben", "50,000", 2021, &["itemizes(ben, 2021)", "itemized_deductions(ben, 2021) = $20,000"])]);
            assert_eq!(of(&mut m, "taxable_income", "ana", 2021), d("37150"));
            assert_eq!(of(&mut m, "taxable_income", "ben", 2021), d("30000"));
        })
    }

    #[test]
    fn not_settled_without_the_indexes() {
        deep(|| {
            let mut m = run_model(&person("ana", "50,000", 2019, &[]));
            assert_eq!(of(&mut m, "standard_deduction", "ana", 2019), UNDECIDED);
            assert_eq!(of(&mut m, "taxable_income", "ana", 2019), UNDECIDED);
        })
    }
}

/// The educator's limit of section 62(a)(2)(D), as (d)(3) increases it after 2017 by the
/// cost-of-living adjustment from 2014, the increase rounded to the nearest $50. The indexes are
/// chosen to give the amounts the IRS published: $250 for 2018 to 2021, $300 for 2022 and 2023.
mod section_62 {
    use super::*;

    fn indexes() -> Vec<Ev> {
        events![index("consumer_price_index", 2014, "200"), index("consumer_price_index", 2016, "240"),
                index("chained_consumer_price_index", 2016, "240"),
                index("chained_consumer_price_index", 2017, "205"),
                index("chained_consumer_price_index", 2020, "212"),
                index("chained_consumer_price_index", 2021, "222"),
                index("chained_consumer_price_index", 2022, "220")]
    }

    fn run_model(events: &[Ev]) -> Model {
        let stubs: Vec<&str> = STUBS.iter().copied().chain(["educator_exclusions"]).collect();
        Section1::new().ledger(&title26().join("sec62.brac").display().to_string(), &stubs, "2024-04-15", events)
    }

    fn teacher(who: &str, year: i32, spent: &str, person: Option<&str>) -> Vec<Ev> {
        let person = person.unwrap_or(who);
        events![ev(who, &format!("educator_hours({who}, {person}, {year}) = 1000")),
                ev(who, &format!("educator_paid({who}, {person}, {year}, development) = ${spent}"))]
    }

    #[test]
    fn the_limit() {
        deep(|| {
            let mut m = run_model(&indexes());
            // 2.5 and 6 percent come to less than $25, and so to nothing; 11 percent to $27.50, and so $50
            for (year, limit) in [(2018, "250"), (2021, "250"), (2022, "300")] {
                assert_eq!(value(&mut m, "educator_limit", &[int(year)]), d(limit), "{}", year);
            }
            // 10 percent is $25 exactly, a half, rounded up
            assert_eq!(value(&mut m, "educator_limit", &[int(2023)]), d("300"));
            // without the indexes for the year before, not settled; and before 2016, $250 as printed
            assert_eq!(value(&mut m, "educator_limit", &[int(2025)]), UNDECIDED);
            assert_eq!(value(&mut m, "educator_limit", &[int(2015)]), d("250"));
        })
    }

    #[test]
    fn each_teacher_on_a_joint_return() {
        deep(|| {
            let mut m = run_model(&events![indexes(), ev("the_cos", "spouse_at_close(the_cos, 2022)"), ev("the_cos", "joint_return(the_cos, 2022)"),
                                           ev("the_cos", "spouse_on_return(the_cos, al, 2022)"), ev("the_cos", "spouse_on_return(the_cos, bea, 2022)"),
                                           ev("the_cos", "income_item(the_cos, 2022, compensation, wages) = $90,000"),
                                           teacher("the_cos", 2022, "500", Some("al")), teacher("the_cos", 2022, "320", Some("bea")),
                                           ev("the_cos", "educator_exclusions(the_cos, bea, 2022) = $100")]);
            // $300 for one, and $320 less the $100 excluded for the other
            assert_eq!(of_more(&mut m, "deduction_62", "the_cos", 2022, &[s("a2D")]), d("520"));
            assert_eq!(of(&mut m, "adjusted_gross_income", "the_cos", 2022), d("89480"));
        })
    }

    #[test]
    fn without_the_indexes_undecided() {
        deep(|| {
            let mut m = run_model(&events![ev("ana", "individual(ana)"), ev("ana", "income_item(ana, 2022, compensation, wages) = $40,000"),
                                           teacher("ana", 2022, "100", None)]);
            assert_eq!(of(&mut m, "adjusted_gross_income", "ana", 2022), UNDECIDED);
            // one who is no teacher has adjusted gross income all the same
            let mut m = run_model(&events![ev("bo", "individual(bo)"), ev("bo", "income_item(bo, 2022, compensation, wages) = $40,000")]);
            assert_eq!(of(&mut m, "adjusted_gross_income", "bo", 2022), d("40000"));
        })
    }
}

/// 1(f)(6)(A): the chained index's values for a year's adjustment are the latest published as of
/// the day the initial value for the August before is.
mod chained_values_as_of {
    use super::*;

    fn set_up() -> Model {
        let bls = "bureau_of_labor_statistics";
        let months: Vec<String> = [10, 11, 12].iter().map(|m| format!("2016-{m:02}"))
            .chain((1..9).map(|m| format!("2017-{m:02}"))).collect();
        let first: Vec<Ev> = months.iter().flat_map(|m| ev(bls, &format!("chained_consumer_price_index({m}, 2017-09-14) = 100"))).collect();
        let revised = events![ev(bls, "chained_consumer_price_index(2016-09, 2016-10-12) = 100"),
                              ev(bls, "chained_consumer_price_index(2016-09, 2017-02-01) = 112"),      // revised before: taken
                              ev(bls, "chained_consumer_price_index(2017-04, 2018-01-10) = 200")];     // revised after: not
        run_model(&events![first, revised])
    }

    #[test]
    fn as_of() {
        deep(|| {
            assert_eq!(value(&mut set_up(), "chained_as_of", &[int(2018)]), h(day(2017, 9, 14)));
        })
    }

    #[test]
    fn latest_by_then() {
        deep(|| {
            let mut m = set_up();
            assert_eq!(value(&mut m, "chained_value", &[int(2018), Value::Period(Period::month(2016, 9))]), h(int(112)));
            assert_eq!(value(&mut m, "chained_value", &[int(2018), Value::Period(Period::month(2017, 4))]), h(int(100)));
            assert_eq!(value(&mut m, "c_cpi_u", &[int(2018), int(2017)]), h(int(101)));
        })
    }
}

/// Made-up index numbers, to try the arithmetic of (f) and (i) on the tables of (a) to (e), which
/// this edition has return in 2026.
mod tables_after_2025 {
    use super::*;

    fn set_up() -> Model {
        let cpi: Vec<Ev> = [(1992, "140"), (1993, "144"), (2002, "180"), (2012, "228"), (2016, "240")].iter()
            .flat_map(|(year, value)| index("consumer_price_index", *year, value)).collect();
        let chained = events![index("chained_consumer_price_index", 2016, "138"), index("chained_consumer_price_index", 2025, "150")];
        let estate = events![ev("fox", "estate(fox)"), ev("fox", "not individual(fox)"),
                             ev("fox", "income_item(fox, 2026, interest, savings) = $12,000"),
                             ev("fox", "deductions_allowed(fox, 2026) = $2,000")];
        run_model(&events![cpi, chained, single("ana", "100,000", 2026), single("ana", "100,000", 2025), estate])
    }

    #[test]
    fn the_adjustment() {
        deep(|| {
            let mut m = set_up();
            assert_eq!(value(&mut m, "cpi", &[int(1992)]), h(int(140)));
            assert_eq!(value(&mut m, "c_cpi_u", &[int(2026), int(2025)]), h(int(150)));
            assert_eq!(value(&mut m, "c_cpi_u", &[int(2026), int(2016)]), h(int(138)));
            assert_eq!(value(&mut m, "cost_of_living_adjustment", &[int(2026), int(1992)]), h(Value::Num(Num::ratio(139, 161))));
            assert_eq!(value(&mut m, "cost_of_living_adjustment", &[int(2026), int(1993)]),
                       h(Value::Num(Num::ratio(150 * 240, 144 * 138).sub(&Num::int(1)))));
            assert_eq!(value(&mut m, "cost_of_living_adjustment", &[int(2025), int(1992)]), NOTHING);
        })
    }

    #[test]
    fn no_tax_on_a_table_with_a_bracket_unknown() {
        deep(|| {
            // without the CPI for 1993, the 36- and 39.6-percent brackets have no start: the rates of
            // the others alone are not the tax
            let cpi: Vec<Ev> = [(1992, "140"), (2002, "180"), (2012, "228"), (2016, "240")].iter()
                .flat_map(|(year, value)| index("consumer_price_index", *year, value)).collect();
            let chained = events![index("chained_consumer_price_index", 2016, "138"), index("chained_consumer_price_index", 2025, "150")];
            let estate = events![ev("fox", "estate(fox)"), ev("fox", "not individual(fox)"),
                                 ev("fox", "income_item(fox, 2026, interest, savings) = $12,000"),
                                 ev("fox", "deductions_allowed(fox, 2026) = $2,000")];
            let mut m = run_model(&events![cpi, chained, estate]);
            assert_eq!(value(&mut m, "bracket_min", &[int(2026), s("e"), int(4)]), NOTHING);
            assert!(matches!(value(&mut m, "bracket_min", &[int(2026), s("e"), int(2)]), Holds::Value(_)));
            assert_eq!(of(&mut m, "taxable_income", "fox", 2026), d("10000"));
            assert_eq!(of_more(&mut m, "tax_at_rates", "fox", 2026, &[s("taxable_income")]), NOTHING);
            let mut m = set_up();
            assert_eq!(of_more(&mut m, "tax_at_rates", "fox", 2026, &[s("taxable_income")]), d("2332.50"));
        })
    }

    #[test]
    fn the_brackets() {
        deep(|| {
            let mut m = set_up();
            let mut start = |table: &str, n: i64| value(&mut m, "bracket_min", &[int(2026), s(table), int(n)]);
            let ds = |xs: &[&str]| -> Vec<Holds> { xs.iter().map(|x| d(x)).collect() };
            assert_eq!((1..8).map(|n| start("c", n)).collect::<Vec<_>>(),
                       ds(&["0", "10125", "41150", "99650", "208300", "452850", "457650"]));
            assert_eq!(start("a", 3), d("82300"));           // the 15-percent bracket ends at twice table (c)'s
            assert_eq!(start("d", 3), d("41150"));           // and at half of table (a)'s
            assert_eq!((start("a", 2), start("d", 2)), (d("20250"), d("10125")));      // the initial bracket amount
            assert_eq!((start("a", 7), start("d", 7)), (d("514850"), d("257425")));    // the applicable threshold
            assert_eq!((1..7).map(|n| start("e", n)).collect::<Vec<_>>(),
                       [d("0"), d("2750"), d("6500"), d("9950"), d("13550"), NOTHING]);
            assert_eq!((1..8).map(|n| value(&mut m, "bracket_rate", &[int(2026), s("c"), int(n)])).collect::<Vec<_>>(),
                       [100, 150, 250, 280, 330, 350, 396].iter().map(|x| h(Value::Num(Num::ratio(*x, 1000)))).collect::<Vec<_>>());
            assert_eq!(value(&mut m, "adjusted", &[int(2026), s("a"), int(2)]), d("68750"));
            assert_eq!(value(&mut m, "adjusted", &[int(2026), s("d"), int(2)]), d("34375"));    // rounded to $25
            let base: Vec<Holds> = (1..8).map(|n| value(&mut m, "bracket_base", &[int(2026), s("c"), int(n)])).collect();
            assert_eq!(base, ds(&["0", "1012.50", "5666.25", "20291.25", "50713.25", "131414.75", "133094.75"]));
        })
    }

    #[test]
    fn the_tax_and_that_it_is_not_settled() {
        deep(|| {
            let mut m = set_up();
            // an estate's taxable income, $10,000, on table (e): 15% of $2,750, 25% of $3,750, 28% of
            // $3,450 and 33% of $50
            assert_eq!(of(&mut m, "taxable_income", "fox", 2026), d("10000"));
            assert_eq!(of(&mut m, "tax_as_figured", "fox", 2026), d("2332.50"));
            assert_eq!(of(&mut m, "tax_imposed", "fox", 2026), UNDECIDED);
            // an individual's taxable income after 2024 is not settled by this edition (section 63)
            for year in [2025, 2026] {
                assert_eq!(of(&mut m, "taxable_income", "ana", year), UNDECIDED);
                assert_eq!(of(&mut m, "tax_imposed", "ana", year), UNDECIDED);
            }
            assert_eq!(of(&mut m, "tax_as_figured", "ana", 2026), UNDECIDED);
            assert_eq!(of(&mut m, "tax_as_figured", "ana", 2025), NOTHING);      // no index for 2017 on record
        })
    }
}

/// Sections 2 and 3, where they change what section 1 alone would say.
mod after_section_1 {
    use super::*;

    fn table() -> Vec<Ev> {
        events![ev("secretary", "ceiling_determined(2018, c) = $100,000"),
                ev("secretary", "table_tax(2018, c, $50,000, $50,050) = $6,945")]
    }

    pub fn home() -> Vec<Ev> {
        events![ev("ana", "household_cost(ana, home, 2018) = $20,000"), ev("ana", "cost_furnished(ana, home, 2018) = $20,000"),
                ev("ana", "own_home(ana, home, 2018)"), ev("ana", "abode_for_year(ana, home, kid, 2018)"),
                ev("ana", "relationship_152(ana, kid) = :son_or_daughter"), ev("kid", "born(kid) = 2010-06-15")]
    }

    #[test]
    fn a_nonresident_alien_is_taxed_elsewhere() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "50,000", 2018), table(), ev("ana", "alien(ana, 2018)")]);
            assert_eq!(of(&mut m, "tax_imposed", "ana", 2018), UNDECIDED);
            assert_eq!(issues(&mut m, "ana", 2018), names(&["gap"]));
        })
    }

    #[test]
    fn the_tables_in_lieu_of_section_1() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "50,000", 2018), table()]);
            assert_eq!(of(&mut m, "tax_imposed", "ana", 2018), d("6945"));
        })
    }

    #[test]
    fn the_tables_say_nothing_of_a_capital_gain() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "50,000", 2018), table(),
                                           ev("ana", "net_capital_gain_1222(ana, 2018) = $5,000")]);
            assert_eq!(of(&mut m, "tax_imposed", "ana", 2018), UNDECIDED);
            assert_eq!(issues(&mut m, "ana", 2018), names(&["gap"]));
        })
    }

    #[test]
    fn a_ceiling_under_20000_is_no_ceiling() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "10,000", 2018), ev("secretary", "ceiling_determined(2018, c) = $15,000"),
                                           ev("secretary", "table_tax(2018, c, $10,000, $10,050) = $1,003")]);
            assert_eq!(of(&mut m, "tax_imposed", "ana", 2018), d("1009.50"));     // section 1's own
        })
    }

    #[test]
    fn the_head_of_a_household() {
        deep(|| {
            let mut m = run_model(&events![single("ana", "60,000", 2018), home()]);
            assert_eq!(of(&mut m, "table_for", "ana", 2018), h(s("b")));
            // married at the close of the year; then one whose spouse died during it; then a nonresident alien
            for more in ["spouse_at_close(ana, 2018)", "spouse_died_during(ana, 2018)", "alien(ana, 2018)"] {
                let mut m = run_model(&events![single("ana", "60,000", 2018), home(), ev("ana", more)]);
                assert_eq!(of(&mut m, "head_of_household", "ana", 2018), NOTHING, "{}", more);
            }
            // a child married at the close of the year, who files a joint return with his spouse only to
            // claim a refund: still a qualifying child ((c)(1)(E)), but not a dependent by reason of
            // section 152(b)(2)
            let mut m = run_model(&events![single("ana", "60,000", 2018), home(), ev("ana", "child_married(ana, kid, 2018)"),
                                           ev("kids", "spouse_on_return(kids, kid, 2018)"), ev("kids", "joint_return(kids, 2018)"),
                                           ev("kids", "refund_only_return(kids, 2018)")]);
            for pred in ["qualifying_child", "not_dependent_152b"] {
                let cell = m.cell(pred, &[s("ana"), s("kid"), int(2018)]).unwrap();
                assert!(!cell.holding.is_empty(), "{}", pred);
            }
            assert_eq!(of(&mut m, "table_for", "ana", 2018), h(s("c")));
        })
    }

    #[test]
    fn a_surviving_spouse_for_two_years() {
        deep(|| {
            let widowed = events![ev("ana", "spouse_died_during(ana, 2016)"), ev("ana", "joint_return_possible(ana, 2016)")];
            let mut m = run_model(&events![single("ana", "60,000", 2018), home(), widowed.clone()]);
            assert_eq!(of(&mut m, "table_for", "ana", 2018), h(s("a")));
            assert_eq!(of(&mut m, "head_of_household", "ana", 2018), NOTHING);
            assert_eq!(of(&mut m, "surviving_spouse", "ana", 2019), NOTHING);
            let mut m = run_model(&events![single("ana", "60,000", 2018), home(), widowed[..1].to_vec(), widowed[2..].to_vec()]);
            assert_eq!(of(&mut m, "table_for", "ana", 2018), h(s("b")));     // no joint return could have been made
        })
    }
}

/// Section 32. 2022's amounts against Rev. Proc. 2021-45, section 3.06, from made-up price indexes
/// in the narrow range that yields every one of them: an adjustment of 0.733935 from 1995, of
/// 0.226392 from 2008 for a joint return's $5,000, and of 0.0321 from 2020 for (i)(1).
mod earned_income_credit {
    use super::*;

    fn run_model(events: &[Ev]) -> Model {
        Section1::new().ledger(&title26().join("sec32.brac").display().to_string(), &STUBS, "2023-04-15", events)
    }

    fn indexes() -> Vec<Ev> {
        events![index("consumer_price_index", 1995, "100"), index("consumer_price_index", 2008, "141.385"),
                index("consumer_price_index", 2016, "200"), index("chained_consumer_price_index", 2016, "200"),
                index("chained_consumer_price_index", 2020, "168"), index("chained_consumer_price_index", 2021, "173.3935")]
    }

    fn worker_aged(who: &str, year: i32, earned: &str, agi: Option<&str>, age: i32) -> Vec<Ev> {
        events![ev(who, &format!("individual({who})")), ev(who, &format!("born({who}) = {}-06-15", year - age)),
                ev(who, &format!("abode_in_us_over_half({who}, {year})")), ev(who, &format!("tins_on_return_32({who}, {year})")),
                ev(who, &format!("wages_includible({who}, {year}) = ${earned}")),
                ev(who, &format!("income_item({who}, {year}, compensation, wages) = ${}", agi.unwrap_or(earned)))]
    }

    fn worker(who: &str, year: i32, earned: &str) -> Vec<Ev> {
        worker_aged(who, year, earned, None, 40)
    }

    fn children(who: &str, year: i32, kids: &[&str]) -> Vec<Ev> {
        kids.iter().flat_map(|kid| events![ev(who, &format!("qualifying_child_32({who}, {kid}, {year})")),
                                           ev(who, &format!("listed_on_return_32({who}, {kid}, {year})"))]).collect()
    }

    fn credit(m: &mut Model, who: &str, year: i64) -> Holds {
        of_more(m, "credit", who, year, &[s("sec32")])
    }

    #[test]
    fn the_2022_amounts() {
        deep(|| {
            // (earned income amount, phaseout amount, joint phaseout amount) as published
            let published = [(0, ("7320", "9160", "15290")), (1, ("10980", "20130", "26260")),
                             (2, ("15410", "20130", "26260")), (3, ("15410", "20130", "26260"))];
            for (n, (earned, single, joint)) in published {
                let names: Vec<String> = (0..n).map(|i| format!("kid{}", i)).collect();
                let kids: Vec<&str> = names.iter().map(|k| k.as_str()).collect();
                let mut m = run_model(&events![indexes(), worker("ana", 2022, "1"), children("ana", 2022, &kids),
                                               worker("the_bos", 2022, "1"), children("the_bos", 2022, &kids),
                                               ev("the_bos", "spouse_at_close(the_bos, 2022)"), ev("the_bos", "joint_return(the_bos, 2022)")]);
                assert_eq!(of(&mut m, "earned_income_amount", "ana", 2022), d(earned), "{}", n);
                assert_eq!(of(&mut m, "phaseout_amount", "ana", 2022), d(single), "{}", n);
                assert_eq!(of(&mut m, "phaseout_amount", "the_bos", 2022), d(joint), "{}", n);
            }
            let mut m = run_model(&events![indexes(), worker("ana", 2022, "1")]);
            assert_eq!(value(&mut m, "disqualified_limit", &[int(2022)]), d("10300"));
        })
    }

    #[test]
    fn the_2022_credit() {
        deep(|| {
            let mut m = run_model(&events![indexes(), worker("ana", 2022, "10,980"), children("ana", 2022, &["kid"]),
                                           worker("the_bos", 2022, "30,000"), children("the_bos", 2022, &["kid", "sis"]),
                                           ev("the_bos", "spouse_at_close(the_bos, 2022)"), ev("the_bos", "joint_return(the_bos, 2022)")]);
            // the most for one child, 34% of $10,980, which the Rev. Proc. gives as $3,733
            assert_eq!(credit(&mut m, "ana", 2022), d("3733.20"));
            // two children, joint: 40% of $15,410, less 21.06% of the $3,740 over $26,260
            assert_eq!(credit(&mut m, "the_bos", 2022), d("5376.356"));
        })
    }

    #[test]
    fn without_the_indexes_undecided() {
        deep(|| {
            let mut m = run_model(&events![worker("ana", 2022, "10,980"), children("ana", 2022, &["kid"])]);
            assert_eq!(credit(&mut m, "ana", 2022), UNDECIDED);
        })
    }

    #[test]
    fn what_bars_it() {
        deep(|| {
            // a specified student must be 24 in 2021; a married person who files apart; disqualified income over $10,000
            let mut m = run_model(&events![worker_aged("stu", 2021, "9,000", None, 22), ev("stu", "specified_student(stu, 2021)"),
                                           worker("mo", 2021, "9,000"), ev("mo", "spouse_at_close(mo, 2021)"),
                                           worker("rich", 2021, "9,000"),
                                           ev("rich", "disqualified_item(rich, 2021, interest_dividends) = $10,001"),
                                           worker("ok", 2021, "9,000")]);
            let none: Vec<Holds> = ["stu", "mo", "rich"].iter().map(|w| credit(&mut m, w, 2021)).collect();
            assert_eq!(none, [NOTHING, NOTHING, NOTHING]);
            assert_eq!(credit(&mut m, "ok", 2021), d("1377"));
            // but one apart from the spouse, with a qualifying child, is not treated as married
            let mut m = run_model(&events![worker("mo", 2021, "9,000"), ev("mo", "spouse_at_close(mo, 2021)"),
                                           ev("mo", "with_qualifying_child_over_half(mo, 2021)"),
                                           ev("mo", "apart_last_six_months(mo, 2021)")]);
            assert_eq!(credit(&mut m, "mo", 2021), d("1377"));
        })
    }

    #[test]
    fn before_2021_open() {
        deep(|| {
            let mut m = run_model(&worker("ana", 2020, "9,000"));
            assert_eq!(credit(&mut m, "ana", 2020), UNDECIDED);
        })
    }
}
