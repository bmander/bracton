//! Seattle's labor standards: against cases written from the City's Q&As by somebody who had not
//! seen the rules, and by hand against the ordinances where those do not reach.

mod common;
mod support;

use bracton::engine::{Model, Suppose};
use bracton::lang;
use common::*;
use std::collections::BTreeSet;
use std::rc::Rc;
use support::*;

const KNOWN_DIFFERENCES: [&str; 5] = [
    // 14.16.015.B.1 counts the year's earlier hours; the Q&A does not say, and the case counts from 241.
    "psst-c13-occasional-300",
    // 14.16.025.F: the 90th day after the commencement of employment; the Q&A, the 90th day of it.
    "psst-f1-ninetieth-day",
    // 2018, for which no wage is encoded: undecided.
    "psst-g3-ahmed", "psst-g3-jojin",
    // 14.22.040 counts 14 days from the first day of the schedule, which the case does not give, and
    // the Q&A from the shift: undecided.
    "ss-h1-fourteen-days",
];

#[test]
fn all() {
    let paths = brac_files(&root().join("cases").join("seattle-labor"));
    assert_eq!(paths.len(), 201);
    let wrong = failing(&paths);
    assert_eq!(wrong.keys().cloned().collect::<BTreeSet<_>>(), names(&KNOWN_DIFFERENCES), "{:?}", wrong);
}

/// What the rules conclude for p(args) from these events: nothing, the kinds of issue it is
/// undecided on, or its value as shown.
fn value(rules: &str, events: &[String], text: &str) -> Got {
    let files = Files::new();
    let lines: String = events.iter().map(|e| format!("event {} on 2026-03-01 attested by {}\n", e,
                                                      if e.starts_with("under_16") { "w" } else { "co" })).collect();
    let path = files.write("l.brac", &format!("ledger l\nuse \"{}/rules/{}.brac\"\n{}", root().display(), rules, lines));
    let mut m = Model::new(Rc::new(lang::load(&path, None).unwrap_or_else(|e| panic!("{}", e))), None, Suppose::new());
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    shown(&mut m, text)
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

// ---- schedules

const BASE: [&str; 7] = ["worldwide_employees(co) = 900", "business_kind(co) = retail", "hourly(co, w)",
                         "at_point_of_sale(co, w)", "seattle_share(co, w) = 100%", "shift(co, w, s) = 2026-03-20",
                         "shift_rate(co, w, s) = $20"];

fn pay(events: &[String]) -> Got {
    let mut all = strings(&BASE);
    all.extend(events.iter().cloned());
    value("seattle_schedule", &all, "change_pay(co, w, s, c)")
}

fn change_made(kind: &str, minutes: u32, made: &str) -> Vec<String> {
    vec![format!("change(co, w, s, c) = {kind}"), format!("change_made(co, w, s, c) = {made}"),
         format!("change_minutes(co, w, s, c) = {minutes}")]
}

fn change(kind: &str) -> Vec<String> {
    change_made(kind, 120, "2026-03-15")
}

fn with(mut events: Vec<String>, more: &[&str]) -> Vec<String> {
    events.extend(strings(more));
    events
}

#[test]
fn hours_lost_are_half() {         // 14.22.050.A.2.a to d
    deep(|| {
        for kind in ["subtracted", "moved_with_loss", "cancelled", "on_call_not_called"] {
            assert_eq!(pay(&change(kind)), is("$20.00"), "{}", kind);
        }
    })
}

#[test]
fn time_moved_without_loss_is_an_hour() {
    deep(|| {
        assert_eq!(pay(&change_made("moved", 0, "2026-03-15")), is("$20.00"));
    })
}

#[test]
fn fourteen_days_run_from_the_schedule() {     // 14.22.040.A and 050.A
    deep(|| {
        let early = change_made("added", 120, "2026-03-03");     // 17 days before the shift
        assert_eq!(pay(&early), on(&["gap"]));
        assert_eq!(pay(&with(early.clone(), &["schedule_from(co, w, s) = 2026-03-14"])), is("$20.00"));
        assert_eq!(pay(&with(early, &["schedule_from(co, w, s) = 2026-03-20"])), Got::Nothing);
    })
}

#[test]
fn a_mass_message_excuses_only_added_hours() {      // 14.22.050.B.2
    deep(|| {
        let why = "change_reason(co, w, s, c) = mass_communication";
        assert_eq!(pay(&with(change("added"), &[why])), Got::Nothing);
        assert_eq!(pay(&with(change("subtracted"), &[why])), is("$20.00"));
    })
}

#[test]
fn access_to_hours() {             // 14.22.050.B.4
    deep(|| {
        assert_eq!(pay(&with(change("added"), &["change_reason(co, w, s, c) = access_to_hours"])), Got::Nothing);
    })
}

#[test]
fn discipline_excuses_only_hours_taken_and_in_writing() {      // 14.22.050.B.6
    deep(|| {
        let why = "change_reason(co, w, s, c) = discipline";
        let writing = "documented(co, w, s, c)";
        assert_eq!(pay(&with(change("subtracted"), &[why])), is("$20.00"));
        assert_eq!(pay(&with(change("subtracted"), &[why, writing])), Got::Nothing);
        assert_eq!(pay(&with(change("added"), &[why, writing])), is("$20.00"));
    })
}

#[test]
fn no_double_pay() {               // 14.22.035.D
    deep(|| {
        let rest = ["shift(co, w, b) = 2026-03-19", "ends(co, w, b) = 24", "starts(co, w, s) = 6",
                    "ends(co, w, s) = 10"];
        assert_eq!(value("seattle_schedule", &with(strings(&BASE), &rest), "rest_pay(co, w, s)"),
                   is("$40.00"));              // four hours, all within ten of midnight
        assert_eq!(pay(&with(change("added"), &rest)), Got::Nothing);
    })
}

// ---- sick time

fn accrued(hours: u32, more: &[&str]) -> Got {
    let mut events = vec!["ftes(co, 2026) = 300".to_string(), "occasional(co, w, 2026)".to_string(),
                          format!("hours_worked(co, w, 2026) = {hours}")];
    events.extend(strings(more));
    value("seattle_sick_time", &events, "accrued(co, w, 2026)")
}

#[test]
fn occasional_workers_hours_count_once_covered() {     // 14.16.015.B.1
    deep(|| {
        assert_eq!(accrued(240, &[]), Got::Nothing);
        assert_eq!(accrued(300, &[]), is("10"));
    })
}

#[test]
fn and_coverage_lasts() {
    deep(|| {
        let before = ["hours_worked(co, w, 2025) = 300", "occasional(co, w, 2025)", "ftes(co, 2025) = 300"];
        assert_eq!(accrued(90, &before), is("3"));
    })
}

// ---- the minimum wage

fn short_hours(hours: u32, events: &[&str]) -> Got {
    let mut all = vec![format!("seattle_hours(co, w, 2026-03-02) = {hours}")];
    all.extend(strings(events));
    value("seattle_wage", &all, "wage_shortfall(co, w, 2026-03-02)")
}

fn short(events: &[&str]) -> Got {
    short_hours(10, events)
}

#[test]
fn tips_and_benefits_do_not_count() {      // 14.19.010, 14.19.040.C
    deep(|| {
        assert_eq!(short(&["wages_for(co, w, 2026-03-02) = $200", "tips_for(co, w, 2026-03-02) = $90",
                           "benefits_for(co, w, 2026-03-02) = $90"]), is("$13.00"));
    })
}

#[test]
fn minors() {                      // 90-060: 85% of $21.30 is $18.105
    deep(|| {
        assert_eq!(short(&["wages_for(co, w, 2026-03-02) = $180", "under_16(w, 2026-03-02)"]), is("$1.05"));
    })
}

#[test]
fn service_charges_count_above_the_state_wage() {     // 90-070: $171.30 by the state
    deep(|| {
        for (wages, want) in [(180, "$0.00"), (160, "$11.30")] {
            let w = format!("wages_for(co, w, 2026-03-02) = ${wages}");
            assert_eq!(short(&[&w, "service_charges_for(co, w, 2026-03-02) = $80"]), is(want));
        }
    })
}

#[test]
fn two_hours_in_two_weeks() {      // 14.19.015.B
    deep(|| {
        let outside = "mostly_outside(co, w, 2026-03-02)";
        assert_eq!(short_hours(2, &[outside, "two_week_hours(co, w, 2026-03-02) = 2"]), Got::Nothing);
        assert_eq!(short_hours(3, &[outside, "two_week_hours(co, w, 2026-03-02) = 3"]), is("$63.90"));
    })
}

#[test]
fn before_2025_is_a_gap() {
    deep(|| {
        assert_eq!(value("seattle_wage", &strings(&["seattle_hours(co, w, 2024-03-04) = 10"]), "wage_floor(w, 2024-03-04)"),
                   on(&["gap"]));
    })
}
