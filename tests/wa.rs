//! Washington payroll law: paid leave and WA Cares premiums, the minimum wage, and overtime.

mod common;
mod support;

use bracton::engine::{Model, Suppose};
use bracton::lang;
use bracton::values::{show, Value};
use common::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use support::ground;

fn terms() -> PathBuf {
    root().join("cases").join("wa").join("terms.brac")
}

const HIRED: &str = "event employs(acme, bo) on 2026-01-05 attested by acme
event works_in_washington(acme, bo) on 2026-01-05 attested by acme
";

fn model_using(events: &str, using: &Path) -> Model {
    let files = Files::new();
    let path = files.write("l.brac", &format!("ledger l\nuse \"{}\"\n{}", using.display(), events));
    Model::new(Rc::new(lang::load(&path, None).unwrap_or_else(|e| panic!("{}", e))), None, Suppose::new())
}

fn model(events: &str) -> Model {
    model_using(events, &terms())
}

/// What holds, as shown: None if nothing does (every rule for it failed), "undecided" if it turns
/// on a question.
fn value(m: &mut Model, pred: &str, args: &[&str]) -> Option<String> {
    let args: Vec<Value> = args.iter().map(|a| ground(a)).collect();
    match m.cell(pred, &args) {
        None => None,
        Some(c) if c.holding.is_empty() => None,
        Some(c) => Some(match m.winner(&c) {
            Some(w) => show(m.insts[w].value.as_ref().unwrap()),
            None => "undecided".to_string(),
        }),
    }
}

fn s(text: &str) -> Option<String> {
    Some(text.to_string())
}

fn hourly_with(rate: &str, hours: u32, week: &str, extra: &str) -> String {
    format!("{HIRED}event agreed_nonexempt(acme, bo) on 2026-01-05 attested by acme\n\
             event agreed_rate(acme, bo) = {rate} on 2026-01-05 attested by acme\n\
             event hours(acme, bo, {week}) = {hours} on 2026-03-08 attested by acme\n{extra}")
}

fn hourly() -> String {
    hourly_with("$40", 45, "2026-03-02", "")
}

fn hourly_extra(extra: &str) -> String {
    hourly_with("$40", 45, "2026-03-02", extra)
}

fn hourly_week(week: &str) -> String {
    hourly_with("$40", 45, week, "")
}

// ---- paid leave

#[test]
fn a_paycheck() {
    deep(|| {
        let mut m = model(&hourly());                      // $1,800 and $100 of federal overtime
        assert_eq!(value(&mut m, "pfml_premium", &["acme", "bo", "2026-03-02"]), s("$21.47"));
        assert_eq!(value(&mut m, "withheld", &["acme", "bo", "2026-03-02", "pfml"]), s("$15.34"));
        assert_eq!(value(&mut m, "employer_tax", &["acme", "bo", "2026-03-02", "pfml"]), s("$6.13"));
        assert_eq!(value(&mut m, "owes", &["acme", "esd", "premiums", "2026-04-30"]), s("$32.49"));
    })
}

#[test]
fn a_small_employer_pays_no_employer_portion() {
    deep(|| {
        let mut m = model(&hourly_extra("event pfml_size(acme, 2026) = 12 on 2025-09-30 attested by esd\n"));
        assert_eq!(value(&mut m, "employer_tax", &["acme", "bo", "2026-03-02", "pfml"]), s("$0.00"));
        assert_eq!(value(&mut m, "owes", &["acme", "esd", "premiums", "2026-04-30"]), s("$26.36"));
    })
}

#[test]
fn an_employer_paying_half_the_employee_share() {
    deep(|| {
        let mut m = model(&hourly_extra("event pfml_covers(acme, bo, 2026) = 0.5 on 2026-01-05 attested by acme\n"));
        assert_eq!(value(&mut m, "withheld", &["acme", "bo", "2026-03-02", "pfml"]), s("$7.67"));
        assert_eq!(value(&mut m, "employer_tax", &["acme", "bo", "2026-03-02", "pfml"]), s("$13.80"));
    })
}

#[test]
fn the_cap() {
    deep(|| {
        // $5,000 an hour for 40 hours: $200,000 in the first week, over the $184,500 base.
        let mut m = model(&hourly_with("$5,000", 40, "2026-03-02", ""));
        assert_eq!(value(&mut m, "pfml_wages", &["acme", "bo", "2026-03-02"]), s("$184,500.00"));
        assert_eq!(value(&mut m, "pfml_premium", &["acme", "bo", "2026-03-02"]), s("$2,084.85"));
        assert_eq!(value(&mut m, "ltss_premium", &["acme", "bo", "2026-03-02"]), s("$1,160.00"));  // no cap
    })
}

#[test]
fn kinds_of_pay() {
    deep(|| {
        let out = |kind: &str| model(&hourly_with("$40", 40, "2026-03-02", &format!(
            "event excluded_pay(acme, bo, 2026-03-02, x, {kind}) = $100 on 2026-03-08 attested by acme\n")));
        let args = ["acme", "bo", "2026-03-13", "2026-03-02"];
        assert_eq!(value(&mut out("retirement_plan"), "premium_wages", &args), s("$1,500.00"));
        assert_eq!(value(&mut out("meals_or_lodging"), "premium_wages", &args), s("$1,600.00"));
        assert_eq!(value(&mut out("cafeteria_plan"), "premium_wages", &args), s("undecided"));
    })
}

#[test]
fn quarters() {
    deep(|| {
        let mut m = model(&hourly_week("2026-09-28"));     // paid on 9 October: the fourth quarter
        let mut key = sym(&["acme", "esd", "premiums"]);
        key.push(day(2027, 1, 31));
        assert!(m.cell("owes", &key).is_some());
    })
}

#[test]
fn a_year_not_listed() {
    deep(|| {
        let mut m = model(&hourly_week("2028-03-06"));
        assert_eq!(value(&mut m, "pfml_premium", &["acme", "bo", "2028-03-06"]), s("undecided"));
    })
}

// ---- WA Cares

#[test]
fn exemption_shown() {
    deep(|| {
        let mut m = model(&hourly_extra("event ltss_exemption_shown(acme, bo) = 2026-03-01 on 2026-03-01 attested by bo\n"));
        assert_eq!(value(&mut m, "withheld", &["acme", "bo", "2026-03-02", "wa_cares"]), None);
        let mut m = model(&hourly_extra("event ltss_exemption_shown(acme, bo) = 2026-03-20 on 2026-03-20 attested by bo\n"));
        assert_eq!(value(&mut m, "withheld", &["acme", "bo", "2026-03-02", "wa_cares"]), s("$11.02"));
    })
}

#[test]
fn temporary_visa_and_opting_in() {
    deep(|| {
        let args = ["acme", "bo", "2026-03-02", "wa_cares"];
        let visa = "event temporary_worker_visa(acme, bo) on 2026-01-05 attested by bo\n".to_string();
        assert_eq!(value(&mut model(&hourly_extra(&visa)), "withheld", &args), None);
        // Asking starts premiums in the next quarter, or at once for a new employee.
        let opted = visa.clone() + "event ltss_participates(acme, bo) = 2025-12-01 on 2025-12-01 attested by bo\n";
        assert_eq!(value(&mut model(&hourly_extra(&opted)), "withheld", &args), s("$11.02"));
        let late = visa + "event ltss_participates(acme, bo) = 2026-02-01 on 2026-02-01 attested by bo\n";
        assert_eq!(value(&mut model(&hourly_extra(&late)), "withheld", &args), None);
        let new = late + "event hired(acme, bo) = 2026-02-01 on 2026-02-01 attested by acme\n";
        assert_eq!(value(&mut model(&hourly_extra(&new)), "withheld", &args), s("$11.02"));
    })
}

#[test]
fn not_before_july_2023() {
    deep(|| {
        assert_eq!(value(&mut model(&hourly_week("2023-03-06")), "ltss_premium", &["acme", "bo", "2023-03-06"]), None);
    })
}

// ---- overtime

fn salaried() -> String {
    HIRED.to_string() + "event weekly_salary(acme, bo) = $1,200 on 2026-01-05 attested by acme
event salary_basis(acme, bo) = $1,200 on 2026-01-05 attested by acme
event salary_for(acme, bo) = 50 on 2026-01-05 attested by acme
event hours(acme, bo, 2026-03-02) = 50 on 2026-03-08 attested by acme
answer exempt_capacity(acme, bo, executive) is yes on 2026-01-05 by owner for acme because \"runs the shop\"
"
}

/// The issues still open, as (predicate, the arguments shown).
fn asked(m: &Model) -> BTreeSet<(String, Vec<String>)> {
    m.open_issues().iter().map(|i| (i.pred.to_string(), i.args.iter().map(show).collect())).collect()
}

#[test]
fn threshold() {
    deep(|| {
        let mut m = model(&salaried());
        assert_eq!(value(&mut m, "wa_salary_threshold", &["acme", "2026-03-02"]), s("$1,541.70"));
    })
}

#[test]
fn exempt_federally_but_not_here() {
    deep(|| {
        let mut m = model(&(salaried() + "answer wa_exempt_capacity(acme, bo, owner_executive) is no on 2026-01-05 \
                                           by owner for acme because \"owns none of it\"\n\
                                           answer wa_exempt_capacity(acme, bo, outside_salesperson) is no on 2026-01-05 \
                                           by owner for acme because \"works in the shop\"\n"));
        assert_eq!(value(&mut m, "premium", &["acme", "bo", "2026-03-02"]), None);
        // $1,200 for 50 hours: $24 an hour, half of it for the ten hours over forty.
        assert_eq!(value(&mut m, "earned", &["acme", "bo", "2026-03-02", "wa_overtime"]), s("$120.00"));
    })
}

#[test]
fn asked_only_what_could_exempt() {
    deep(|| {
        // Below the threshold, and neither an owner nor told of being an outside salesperson.
        assert!(model(&salaried()).open_issues().is_empty());
        let owner = salaried() + "event equity_share(acme, bo) = 25% on 2026-01-05 attested by acme\n";
        let want: BTreeSet<(String, Vec<String>)> = [("wa_exempt_capacity".to_string(),
            vec!["acme".to_string(), "bo".to_string(), "owner_executive".to_string()])].into();
        assert_eq!(asked(&model(&owner)), want);
    })
}

#[test]
fn above_the_threshold() {
    deep(|| {
        let m = model(&salaried().replace("$1,200", "$1,600"));
        let got: BTreeSet<String> = m.open_issues().iter().filter(|i| &*i.pred == "wa_exempt_capacity")
            .map(|i| show(&i.args[2])).collect();
        assert_eq!(got, support::names(&["executive", "administrative", "professional", "computer_professional"]));
    })
}

#[test]
fn computer_professional_by_the_hour() {
    deep(|| {
        let events = HIRED.to_string() + "event agreed_rate(acme, bo) = $40 on 2026-01-05 attested by acme
event hourly_rate_of(acme, bo) = $40 on 2026-01-05 attested by acme
event hours(acme, bo, 2026-03-02) = 45 on 2026-03-08 attested by acme
answer exempt_capacity(acme, bo, computer_employee) is yes on 2026-01-05 by owner for acme because \"writes software\"
";
        let mut m = model(&events);
        assert_eq!(value(&mut m, "wa_computer_hourly", &["acme", "2026-03-02"]), s("$59.955"));
        assert_eq!(value(&mut m, "earned", &["acme", "bo", "2026-03-02", "wa_overtime"]), s("$100.00"));
    })
}

#[test]
fn nothing_added_when_federal_law_pays() {
    deep(|| {
        let mut m = model(&hourly());
        assert_eq!(value(&mut m, "earned", &["acme", "bo", "2026-03-02", "wa_overtime"]), None);
        assert!(m.open_issues().is_empty());
    })
}

// ---- the minimum wage

fn period() -> String {
    HIRED.to_string() + "event wa_hours(acme, bo, 2026-03-01) = 80 on 2026-03-15 attested by acme
event wages_due(acme, bo, 2026-03-01) = 2026-03-20 on 2026-03-15 attested by acme
"
}

#[test]
fn shortfall() {
    deep(|| {
        let args = ["acme", "bo", "state_minimum_wage", "2026-03-01"];
        let mut m = model(&(period() + "event wages_for(acme, bo, 2026-03-01) = $1,300 on 2026-03-15 attested by acme\n"));
        assert_eq!(value(&mut m, "owes", &args), s("$70.40"));
        let mut m = model(&(period() + "event wages_for(acme, bo, 2026-03-01) = $1,400 on 2026-03-15 attested by acme\n"));
        assert_eq!(value(&mut m, "owes", &args), None);
    })
}

#[test]
fn with_seattle() {
    deep(|| {
        let seattle = root().join("rules").join("seattle_wage.brac");
        let mut base = period().replace("event employs(acme, bo) on 2026-01-05 attested by acme\n", "");
        base += "event wages_for(acme, bo, 2026-03-01) = $1,300 on 2026-03-15 attested by acme\n";
        let all_here = base.clone() + "event seattle_hours(acme, bo, 2026-03-01) = 80 on 2026-03-15 attested by acme\n";
        let mut m = model_using(&all_here, &seattle);
        assert_eq!(value(&mut m, "owes", &["acme", "bo", "state_minimum_wage", "2026-03-01"]), None);
        assert_eq!(value(&mut m, "owes", &["acme", "bo", "minimum_wage", "2026-03-01"]), s("$404.00"));
        let partly = base + "event seattle_hours(acme, bo, 2026-03-01) = 30 on 2026-03-15 attested by acme\n";
        let mut m = model_using(&partly, &seattle);
        assert_eq!(value(&mut m, "state_shortfall", &["acme", "bo", "2026-03-01"]), s("undecided"));
    })
}
