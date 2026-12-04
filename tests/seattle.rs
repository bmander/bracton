//! Seattle's taxes against the worked examples in the Director's Rules, and by hand beyond them.

mod common;
mod support;

use bracton::engine::{Model, Suppose};
use bracton::lang;
use bracton::values::{py_str, show};
use common::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use support::*;

fn cases() -> PathBuf {
    root().join("cases").join("seattle")
}

// The City figures tax on 40 percent for 770 hours of 1,920, where example 28 of the same rule uses
// 46.875 percent for 900. No one way of rounding does both.
const KNOWN_DIFFERENCES: [&str; 1] = ["5-981-10"];

#[test]
fn all() {
    let paths = brac_files(&cases());
    assert_eq!(paths.len(), 66);
    let wrong = failing(&paths);
    assert_eq!(wrong.keys().cloned().collect::<BTreeSet<_>>(), names(&KNOWN_DIFFERENCES), "{:?}", wrong);
}

/// The files in a directory, by name, with what each says.
fn contents(dir: &Path) -> BTreeMap<String, String> {
    std::fs::read_dir(dir).unwrap().flatten()
        .map(|e| (e.file_name().to_string_lossy().to_string(), std::fs::read_to_string(e.path()).unwrap()))
        .collect()
}

#[test]
fn files_are_what_the_tool_writes() {
    let d = Files::new();
    // the tool is a program of the workspace's tools package, built (if it has to be) and run here
    let status = std::process::Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--release", "-p", "tools", "--bin", "seattle_cases", "--"])
        .arg(&d.dir).current_dir(root()).status().unwrap();
    assert!(status.success());
    assert_eq!(contents(&d.dir), contents(&cases()));
}

// ---- files of the tests' own

const RULES: [&str; 3] = ["seattle_payroll", "seattle_housing", "seattle_bo"];

fn model(events: &str) -> Model {
    let files = Files::new();
    let uses: String = RULES.iter().map(|r| format!("use \"{}/rules/{}.brac\"\n", root().display(), r)).collect();
    let path = files.write("l.brac", &format!("ledger l\n{}{}", uses, events));
    let m = Model::new(Rc::new(lang::load(&path, None).unwrap_or_else(|e| panic!("{}", e))), None, Suppose::new());
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    m
}

fn ev(text: &str) -> String {
    format!("event {} on 2026-12-31 attested by co\n", text)
}

fn person_in(w: &str, amount: u64, year: i32, kind: &str) -> String {
    ev(&format!("payment(co, {w}, {year}, 4, pay, {kind}) = ${amount}")) + &ev(&format!("duties_at(co, {w}, {year}, hq) = 100%"))
}

fn person(w: &str, amount: u64) -> String {
    person_in(w, amount, 2026, "salary")
}

fn base_for(year: i32, prior: u64) -> String {
    ev("business_location(co, hq) = seattle") + &ev(&format!("reported_payroll(co, {}) = ${}", year - 1, prior))
}

fn base() -> String {
    base_for(2026, 20000000)
}

fn pet_in(m: &mut Model, year: i32) -> Got {
    shown(m, &format!("owes(co, seattle, payroll_expense_tax, {year})"))
}

fn pet(m: &mut Model) -> Got {
    pet_in(m, 2026)
}

// ---- the payroll expense tax

#[test]
fn cliff() {
    deep(|| {
        // 0.746% of the whole at the floor, and nothing a dollar below it
        assert_eq!(pet(&mut model(&(base() + &person("a", 194452)))), is("$1,450.61"));
        assert_eq!(pet(&mut model(&(base() + &person("a", 194451)))), Got::Nothing);
    })
}

#[test]
fn threshold() {
    deep(|| {
        for (prior, want) in [(9074409, is("$1,492.00")), (9074408, Got::Nothing)] {
            let mut m = model(&(base_for(2026, prior) + &person("a", 200000)));
            assert_eq!(pet(&mut m), want);
        }
    })
}

#[test]
fn unlisted_kind_is_undecided() {
    deep(|| {
        let mut m = model(&(base() + &person_in("a", 500000, 2026, "crypto")));
        assert_eq!(pet(&mut m), on(&["gap"]));
    })
}

#[test]
fn unrecorded_place_is_undecided() {
    deep(|| {
        let mut m = model(&(base() + &ev("payment(co, a, 2026, 4, pay, salary) = $500000")));
        assert_eq!(pet(&mut m), on(&["gap"]));
    })
}

#[test]
fn year_without_thresholds_is_undecided() {
    deep(|| {
        let mut m = model(&(base_for(2031, 20000000) + &person_in("a", 500000, 2031, "salary")));
        assert_eq!(pet_in(&mut m, 2031), on(&["gap"]));
    })
}

#[test]
fn stipend_turns_on_a_judgment() {
    deep(|| {
        let events = base() + &person("a", 190000) + &ev("payment(co, a, 2026, 2, phone, stipend) = $6000");
        assert_eq!(pet(&mut model(&events)), on(&["judgment"]));
        for (answer, want) in [("yes", Got::Nothing), ("no", is("$1,462.16"))] {       // 0.746% of 196,000
            let mut m = model(&(events.clone() + &format!("answer covers_job_cost(co, a, phone) is {answer} \
                                                           on 2026-12-31 by cfo for co because \"x\"\n")));
            assert_eq!(pet(&mut m), want);
        }
    })
}

#[test]
fn draws_are_limited_by_net_income() {
    deep(|| {
        let mut m = model(&(base() + &person_in("a", 900000, 2026, "draw") + &ev("net_income(co, a, 2026) = $300000")));
        assert_eq!(shown(&mut m, "compensation(co, a, 2026, 4)"), is("$300,000.00"));
    })
}

#[test]
fn half_in_each_of_two_cities() {
    deep(|| {
        let mut m = model(&(base() + &ev("payment(co, a, 2026, 4, pay, salary) = $500000")
                            + &ev("service_in(co, a, 2026, seattle) = 50%")
                            + &ev("service_in(co, a, 2026, kent) = 50%")));
        assert_eq!(shown(&mut m, "in_seattle(co, a, 2026, payroll)"), is("1"));
    })
}

#[test]
fn methods_are_elected_for_each_tax() {
    deep(|| {
        let mut m = model(&(base() + &person("a", 2000000)
                            + &ev("elects_hours(co, housing, 2026)")
                            + &ev("hours_in_seattle(co, a, 2026) = 480")
                            + &ev("full_time(co, a, 2026)")));
        assert_eq!(shown(&mut m, "in_seattle(co, a, 2026, payroll)"), is("1"));
        assert_eq!(shown(&mut m, "in_seattle(co, a, 2026, housing)"), is("0.25"));
    })
}

#[test]
fn healthcare_range_was_not_adjusted_before_2024() {
    deep(|| {
        // 410,000 is in the first level for 2022 but above the deduction's 400,000: 0.7%
        for (amount, want) in [(399999, Got::Nothing), (410000, is("$2,870.00"))] {
            let mut m = model(&(base_for(2022, 20000000) + &person_in("a", amount, 2022, "salary")
                                + &ev("healthcare_claimed(co, 2022)")
                                + "answer nonprofit_healthcare(co, 2022) is yes on 2026-12-31 \
                                   by cfo for co because \"x\"\n"));
            assert_eq!(pet_in(&mut m, 2022), want);
        }
    })
}

#[test]
fn wholly_preempted_is_a_judgment() {
    deep(|| {
        let events = base() + &person("a", 200000) + &ev("preemption_claimed(co, 2026)");
        assert_eq!(pet(&mut model(&events)), on(&["judgment"]));
        let mut m = model(&(events + "answer preempted(co, 2026) is yes on 2026-12-31 by cfo for co \
                                      because \"an insurer\"\n"));
        assert_eq!(pet(&mut m), Got::Nothing);
    })
}

#[test]
fn methods_must_match_for_the_exemption() {    // 5.38.025.D
    deep(|| {
        let events = ev("business_location(co, hq) = seattle") + &person("a", 200000)
            + &person_in("b", 10000000, 2025, "salary") + &ev("elects_hours(co, payroll, 2026)")
            + &ev("only_in_seattle(co, a, 2026)");
        assert_eq!(pet(&mut model(&events)), on(&["gap"]));
    })
}

#[test]
fn temporary_workers_from_an_agency() {        // 5.38.050.D against example 32
    deep(|| {
        let events = base() + &person("a", 200000) + &ev("engaged_from_agency(co, t, 2026) = temps");
        assert_eq!(pet(&mut model(&events)), on(&["gap"]));
    })
}

// ---- the social housing tax

#[test]
fn before_2025() {
    deep(|| {
        let m = model(&(base_for(2024, 20000000) + &person_in("a", 3000000, 2024, "salary")));
        let housing: Vec<_> = m.obligations().into_iter().filter(|(k, _)| show(&k[2]) == "social_housing_tax").collect();
        assert!(housing.is_empty());
    })
}

#[test]
fn preempted() {
    deep(|| {
        let m = model(&(base() + &person("a", 3000000)
                        + &ev("preemption_claimed(co, 2026)")
                        + "answer preempted(co, 2026) is yes on 2026-12-31 by cfo for co because \"x\"\n"));
        assert!(m.obligations().is_empty());
    })
}

// ---- the business license tax

fn gross(rows: &[(u32, &str, u64)]) -> String {
    rows.iter().map(|(q, c, a)| ev(&format!("gross_income(co, 2026, {q}, {c}) = ${a}"))).collect()
}

fn tax(events: &str) -> Got {
    shown(&mut model(events), "owes(co, seattle, business_license_tax, 2026)")
}

#[test]
fn highest_rate_first() {
    deep(|| {
        // 1.5M of service all deducted; 0.5M of retail's 1.5M
        assert_eq!(tax(&gross(&[(4, "service", 1500000), (4, "retailing", 1500000)])), is("$3,420.00"));
    })
}

#[test]
fn exactly_at_the_threshold() {
    deep(|| {
        assert_eq!(tax(&gross(&[(4, "service", 2000000)])), Got::Nothing);
    })
}

#[test]
fn quarterly_takes_the_earliest_quarter_first() {
    deep(|| {
        let rows = gross(&[(1, "retailing", 2000000), (2, "service", 2000000)]);
        assert_eq!(tax(&rows), is("$6,840.00"));       // by the year: service all deducted
        assert_eq!(tax(&(rows + &ev("files_quarterly(co, 2026)"))), is("$13,160.00"));
    })
}

#[test]
fn the_taxpayer_may_choose() {         // 5.45.100.W
    deep(|| {
        let rows = gross(&[(4, "service", 1500000), (4, "retailing", 1500000)]);
        let chosen = ev("deduction_chosen(co, 2026, 4, retailing) = $1500000")
            + &ev("deduction_chosen(co, 2026, 4, service) = $500000");
        assert_eq!(tax(&(rows + &chosen)), is("$6,580.00"));     // what is left: 1M of service
    })
}

#[test]
fn whether_the_threshold_counts_the_deduction() {      // 5.55.040.D.1
    deep(|| {
        let rows = gross(&[(4, "service", 3000000)]) + &ev("contests_threshold(co, 2026)");
        assert_eq!(tax(&rows), on(&["judgment"]));
        let ruled = |answer: &str| format!("answer all_deductions(co, 2026) is {answer} on 2026-12-31 \
                                            by examiner for hearing_examiner because \"x\"\n");
        assert_eq!(tax(&(rows.clone() + &ruled("yes"))), Got::Nothing);
        assert_eq!(tax(&(rows + &ruled("no"))), is("$6,580.00"));
    })
}

#[test]
fn annual_return_due_april_15() {      // 5.55.040.A, RCW 82.32.045(3)
    deep(|| {
        let m = model(&gross(&[(4, "service", 3000000)]));
        let obligations = m.obligations();
        assert_eq!(obligations.iter().map(|(k, _)| py_str(&k[3])).collect::<Vec<_>>(), ["2026"]);
        let w = m.winner(&obligations[0].1).unwrap();
        assert_eq!(py_str(m.insts[w].due.as_ref().unwrap()), "2027-04-15");
    })
}

#[test]
fn unlisted_class_is_undecided() {
    deep(|| {
        assert_eq!(tax(&gross(&[(4, "wizardry", 9000000)])), on(&["gap"]));
    })
}
