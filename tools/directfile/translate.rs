//! Bracton cases from IRS Direct File's test scenarios, with what Direct File computes as the outcome.
//!
//!     cargo run --release -p tools --bin directfile_translate -- SCENARIOS COMPUTED cases/title26/directfile
//!
//! SCENARIOS is direct-file/backend/src/test/resources/scenarios of github.com/IRS-Public/direct-file:
//! each file the facts a filer wrote, as Direct File's fact graph keeps them. COMPUTED holds, for each,
//! what the fact graph derives from them, as Runner.scala here writes it. A case is written for each
//! scenario this translates; the others are listed, with what stands in the way.
//!
//! What a scenario says goes into the case as events: the filing status, each filer's day of birth
//! and blindness, the items of income, the members of the household and what section 152 asks of
//! each, the educator's expenses, unemployment compensation and social security benefits, the
//! interest paid on student loans. What Direct File works out under law that is not encoded here goes
//! in as assumptions, at Direct File's figure: the deduction of section 223. What Bracton works out
//! is expected at Direct File's figure: gross income, adjusted gross income, the standard deduction,
//! taxable income and the tax; what sections 85 and 86 include; the deduction of section 221; who is
//! a qualifying child and a dependent; the head of a household, the surviving spouse, the earned
//! income credit.

use bracton::json::{text_of, truthy};
use bracton::text::is_space;
use serde_json::{Map, Value as Json};
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};

const YEAR: i64 = 2024;
const ON: &str = "2025-04-15";
const SOURCE: &str = "github.com/IRS-Public/direct-file, direct-file/backend/src/test/resources/scenarios";

const STATUSES: [&str; 5] = ["single", "marriedFilingJointly", "marriedFilingSeparately", "headOfHousehold",
                             "qualifiedSurvivingSpouse"];

fn died(year_of_death: Option<&str>) -> Option<i64> {
    match year_of_death {
        Some("taxYearMinusOne") => Some(YEAR - 1),
        Some("taxYearMinusTwo") => Some(YEAR - 2),
        _ => None,
    }
}

/// What the scenario needs that is not translated yet.
struct NotYet(String);

type Facts = Map<String, Json>;
type Computed = Map<String, Json>;
type Lines = Vec<String>;

fn not_yet<T>(why: impl Into<String>) -> Result<T, NotYet> {
    Err(NotYet(why.into()))
}

fn item<'a>(facts: &'a Facts, path: &str) -> Option<&'a Json> {
    match facts.get(path) {
        None | Some(Json::Null) => None,
        Some(v) => match v.get("item").unwrap_or_else(|| panic!("KeyError: 'item' in {}", path)) {
            Json::Null => None,
            i => Some(i),
        },
    }
}

fn items(facts: &Facts, path: &str) -> Vec<String> {
    let v = item(facts, path);
    if !truthy(v) {
        return vec![];
    }
    v.unwrap()["items"].as_array().expect("items").iter().map(|x| text_of(Some(x))).collect()
}

/// The first of an enum's values, or None.
fn first_value(v: Option<&Json>) -> Option<String> {
    if !truthy(v) {
        return None;
    }
    match v.unwrap().get("value") {
        None => None,
        Some(list) => match &list.as_array().expect("value")[0] {
            Json::Null => None,
            x => Some(text_of(Some(x))),
        },
    }
}

fn enum_(facts: &Facts, path: &str) -> Option<String> {
    let v = item(facts, path);
    if !truthy(v) {
        return None;
    }
    match &v.unwrap()["value"].as_array().expect("value")[0] {
        Json::Null => None,
        x => Some(text_of(Some(x))),
    }
}

fn shown(v: &Option<String>) -> String {
    v.clone().unwrap_or_else(|| "None".into())
}

fn get<'a>(computed: &'a Computed, path: &str) -> Option<&'a str> {
    computed.get(path).map(|v| v.as_str().unwrap_or_else(|| panic!("{} is not text", path)))
}

fn get_or<'a>(computed: &'a Computed, path: &str, default: &'a str) -> &'a str {
    get(computed, path).unwrap_or(default)
}

/// A decimal number kept exactly: a sign, the digits and an exponent.
#[derive(Clone, Copy, Debug)]
struct Decimal {
    negative: bool,
    digits: u128,
    exponent: i32,
}

impl Decimal {
    fn parse(text: &str) -> Decimal {
        let bad = || -> ! { panic!("decimal.InvalidOperation: {:?}", text) };
        let (negative, digits, exponent) = bracton::form::decimal(text).unwrap_or_else(|| bad());
        Decimal {
            negative,
            digits: digits.parse().unwrap_or_else(|_| bad()),
            exponent: i32::try_from(exponent).unwrap_or_else(|_| bad()),
        }
    }

    fn below_zero(&self) -> bool {
        self.negative && self.digits != 0
    }

    fn whole(&self) -> bool {
        self.exponent >= 0 || match 10u128.checked_pow((-self.exponent) as u32) {
            Some(by) => self.digits % by == 0,
            None => self.digits == 0,
        }
    }

    /// The number scaled to the exponent given, which is not more than its own.
    fn scaled(&self, exponent: i32) -> i128 {
        let n = 10u128.checked_pow((self.exponent - exponent) as u32).and_then(|by| self.digits.checked_mul(by))
            .and_then(|n| i128::try_from(n).ok()).expect("too large");
        if self.negative { -n } else { n }
    }

    fn compare(&self, other: &Decimal) -> Ordering {
        let e = self.exponent.min(other.exponent);
        self.scaled(e).cmp(&other.scaled(e))
    }

    /// Fixed to so many places, rounded half to even, with commas between thousands.
    fn fixed(&self, places: u32) -> String {
        let shift = self.exponent + places as i32;
        let n: u128 = if shift >= 0 {
            10u128.checked_pow(shift as u32).and_then(|by| self.digits.checked_mul(by)).expect("too large")
        } else if -shift > 38 {
            0
        } else {
            let by = 10u128.pow((-shift) as u32);
            let (q, r) = (self.digits / by, self.digits % by);
            let twice = r * 2;
            if twice > by || twice == by && q % 2 == 1 { q + 1 } else { q }
        };
        let mut text = n.to_string();
        if text.len() <= places as usize {
            text = format!("{}{}", "0".repeat(places as usize + 1 - text.len()), text);
        }
        let (whole, frac) = text.split_at(text.len() - places as usize);
        let mut grouped = String::new();
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i) % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(c);
        }
        let sign = if self.negative { "-" } else { "" };
        if places == 0 { format!("{}{}", sign, grouped) } else { format!("{}{}.{}", sign, grouped, frac) }
    }
}

/// $1,234.50, or $1,234 for whole dollars, from Direct File's "1234.50".
fn money(text: &str) -> String {
    let mut d = Decimal::parse(text);
    let sign = if d.below_zero() {
        d.negative = false;
        "-"
    } else {
        ""
    };
    let places = if d.whole() { 0 } else { 2 };
    format!("{}${}", sign, d.fixed(places))
}

fn case_name(stem: &str) -> String {
    let mut name = String::new();
    for c in stem.to_lowercase().chars() {
        if c.is_ascii_digit() || c.is_ascii_lowercase() {
            name.push(c);
        } else if !name.ends_with('_') {
            name.push('_');
        }
    }
    let name = name.trim_matches('_').to_string();
    if name.chars().next().expect("IndexError: string index out of range").is_alphabetic() {
        name
    } else {
        format!("s{}", name)
    }
}

fn file_name(stem: &str) -> String {
    let mut name = String::new();
    let mut space = false;
    for c in stem.chars() {
        if is_space(c) {
            if !space {
                name.push('-');
            }
            space = true;
        } else {
            name.push(c);
            space = false;
        }
    }
    name + ".brac"
}

/// Each filer Direct File says was a K-12 educator, with the expenses Direct File has for the
/// filer, as paid in the work: section 162(a) allows them, and section 62(a)(2)(D) limits them.
fn educators(t: &str, joint: bool, computed: &Computed) -> Lines {
    let mut out = Vec::new();
    for (name, did, spent) in [("primary", "/tpWasK12Educator", "/primaryEducatorExpenses"),
                               ("spouse", "/spouseWasK12Educator", "/secondaryEducatorExpenses")] {
        if get(computed, did) == Some("true") && get_or(computed, spent, "0.00") != "0.00" && (joint || name == "primary") {
            let person = if joint { name } else { t };
            out.push(format!("# Direct File asks only whether {} was a K-12 educator, which is 900 hours (section 62(d)(1)(A)),", name));
            out.push("# and not which of the kinds the expenses were".into());
            out.push(format!("event educator_hours({}, {}, {}) = 900 on {} attested by {}", t, person, YEAR, ON, t));
            out.push(format!("event educator_paid({}, {}, {}, classroom) = {} on {} attested by {}",
                             t, person, YEAR, money(get(computed, spent).unwrap()), ON, t));
        }
    }
    if !out.is_empty() {
        out.insert(0, String::new());
    }
    out
}

fn translate(stem: &str, facts: &Facts, computed: &Computed) -> Result<String, NotYet> {
    let status = enum_(facts, "/filingStatus");
    let status = match status {
        Some(s) if STATUSES.contains(&s.as_str()) => s,
        _ => return not_yet(format!("the filing status {}", shown(&status))),
    };

    let filers = items(facts, "/filers");
    let primary = filers.iter().find(|f| truthy(item(facts, &format!("/filers/#{}/isPrimaryFiler", f))))
        .expect("StopIteration").clone();
    let spouse = filers.iter().find(|f| **f != primary).cloned().unwrap_or_else(|| "None".into());
    let joint = status == "marriedFilingJointly";
    let t = if joint { "couple" } else { "primary" };
    let mut people = vec![("primary", primary)];
    if joint {
        people.push(("spouse", spouse));
    }

    let mut out: Lines = vec![
        format!("case {} \"Direct File's scenario {}\"", case_name(stem), stem),
        format!("# The facts of {}.json, as far as they are translated, and what Direct File's fact graph", stem),
        "# works out from them, as tools/directfile/translate.rs writes them. The scenario is in".into(),
        format!("# {}.", SOURCE),
        "# Each value assumed is Direct File's, where the law it rests on is not encoded here.".into(),
        "".into(),
        "use cases.title26.price_indexes".into(),
        "use cases.title26.tax_tables".into(),
        "use cases.title26.eic_tables".into(),
        "use rules.title26.sec1".into(),
        "use rules.title26.sec32".into(),
        "use rules.title26.sec152".into(),
        "".into(),
        format!("# filing status: {}", status),
    ];
    if joint {
        out.push(format!("event individual(couple) on {} attested by couple", ON));
        out.push(format!("event spouse_at_close(couple, {}) on {} attested by couple", YEAR, ON));
        out.push(format!("event joint_return(couple, {}) on {} attested by couple", YEAR, ON));
        for (name, _) in &people {
            out.push(format!("event spouse_on_return(couple, {}, {}) on {} attested by couple", name, YEAR, ON));
        }
    } else {
        out.push(format!("event individual(primary) on {} attested by primary", ON));
        if status == "marriedFilingSeparately" || enum_(facts, "/maritalStatus").as_deref() == Some("married") {
            out.push(format!("event spouse_at_close(primary, {}) on {} attested by primary", YEAR, ON));
            if truthy(item(facts, "/writableLivedApartLastSixMonths")) {
                out.push(format!("event spouse_away_last_half(primary, home, {}) on {} attested by primary", YEAR, ON));
            }
        }
        if status == "marriedFilingSeparately" {
            out.push(format!("event files_as_married_separately(primary, {}) on {} attested by primary", YEAR, ON));
        }
    }

    for (name, fid) in &people {
        let at = |k: &str| item(facts, &format!("/filers/#{}/{}", fid, k));
        if let Some(born) = at("dateOfBirth").filter(|b| truthy(Some(b))) {
            out.push(format!("event born({}) = {} on {} attested by {}", name, text_of(Some(&born["date"])), ON, name));
        }
        out.extend(citizenship(name, &at)?);
        if truthy(at("isBlind")) {
            out.push(format!("# Direct File asks only whether {} is blind; section 63(f)(4) asks the acuity, here the", name));
            out.push("# most that is blind".into());
            out.push(format!("event visual_acuity({}, {}, {}) = 200 on {} attested by {}", t, name, YEAR, ON, t));
        }
    }
    if get(computed, "/treatFilersAsDependents") == Some("true") {
        if joint {
            return not_yet("a joint return whose filers Direct File treats as dependents");
        }
        out.push("# Direct File treats the filer as another's dependent, on the filer's word that another may claim".into());
        out.push("# the filer (treatFilersAsDependents: the claimer must file, or files for more than a refund).".into());
        out.push("# Who the other is, and what section 152 asks of the two, it does not ask, so that is not stated,".into());
        out.push("# and section 152 finds no one: see KNOWN_DIFFERENCES in tests/directfile.rs".into());
        let Some(earned) = get(computed, "/earnedIncomePlusBothTPCombatPay") else {
            return not_yet("a dependent filer without Direct File's earned income");
        };
        out.push(format!("event earned_income(primary, {}) = {} on {} attested by primary", YEAR, money(earned), ON));
    }

    if status == "qualifiedSurvivingSpouse" {
        let Some(died) = died(enum_(facts, "/yearOfSpouseDeath").as_deref()) else {
            return not_yet("a surviving spouse whose spouse died in a year Direct File does not name");
        };
        out.push(format!("event spouse_died_during(primary, {}) on {} attested by primary", died, ON));
        if truthy(item(facts, "/canFileJointlyYearOfSpouseDeath")) {
            out.push(format!("event joint_return_possible(primary, {}) on {} attested by primary", died, ON));
        }
    }
    out.extend(household(t, &status, facts, computed)?);
    if status == "single" && !items(facts, "/familyAndHousehold").is_empty() {
        out.push("# the return is made as single, whatever else the filer might be".into());
        out.push(format!("event files_as_single(primary, {}) on {} attested by primary", YEAR, ON));
    }

    out.extend(income(t, computed));
    out.extend(educators(t, joint, computed));
    out.extend(part_ii(t, &status, computed));
    out.extend(education_loans(t, facts));
    let mut assumed = Vec::new();
    let hsa = get_or(computed, "/hsaTotalDeductibleAmount", "0.00");
    if hsa != "0.00" {
        assumed.push(format!("assume deduction_223({}, {}) = {} because \"Direct File's HSA deduction\"", t, YEAR, money(hsa)));
    }
    if !assumed.is_empty() {
        out.push("".into());
        out.push("# what Direct File works out under law not encoded here".into());
        out.extend(assumed);
    }

    let (eitc_events, eitc_expected) = eitc_facts(t, facts, computed)?;
    out.extend(eitc_events);

    out.push("".into());
    out.push("# what Direct File works out, and Bracton should".into());
    // Direct File rounds the part of the benefits section 86 includes to whole dollars, as the return
    // shows it; the section does not round, and what rests on it may differ by the cents
    let benefits = get_or(computed, "/socialSecurityBenefits", "0.00") != "0.00";
    for (pred, path) in [("gross_income", "/totalIncome"), ("adjusted_gross_income", "/agi"),
                         ("standard_deduction", "/standardOrItemizedDeductions"),
                         ("taxable_income", "/taxableIncome"), ("tax_imposed", "/tentativeTaxFromTaxableIncome")] {
        let Some(amount) = get(computed, path) else { continue };
        let mut within = "";
        if benefits && ["gross_income", "adjusted_gross_income", "taxable_income"].contains(&pred) {
            within = " within $0.50";
        }
        if pred == "tax_imposed"
            && Decimal::parse(get_or(computed, "/taxableIncome", "0")).compare(&Decimal::parse("100000")) != Ordering::Less {
            // over the Tax Table, the tax is figured to the cent; the return shows it in whole dollars,
            // as section 6102 and the regulations under it allow
            within = " within $0.50";
        }
        out.push(format!("expect {}({}, {}) = {}{}", pred, t, YEAR, money(amount), within));
    }
    let unemployment = get_or(computed, "/unemploymentCompensation", "0.00");
    if unemployment != "0.00" {
        out.push(format!("expect included_by_part_ii({}, {}, sec85) = {}", t, YEAR, money(unemployment)));
    }
    if benefits {
        out.push(format!("expect included_by_part_ii({}, {}, sec86) = {} within $0.50", t, YEAR,
                         money(get_or(computed, "/taxableSocialSecurityBenefits", "0.00"))));
    }
    let loan = get_or(computed, "/studentLoanInterestAdjustmentAmount", "0.00");
    if loan != "0.00" {
        out.push(format!("expect deduction_221({}, {}) = {}", t, YEAR, money(loan)));
    }
    if status == "headOfHousehold" {
        out.push(format!("expect head_of_household({}, {})", t, YEAR));
    }
    if status == "qualifiedSurvivingSpouse" {
        out.push(format!("expect surviving_spouse({}, {})", t, YEAR));
    }
    out.extend(eitc_expected);
    out.extend(household_expected(t, facts, computed));
    Ok(out.join("\n") + "\n")
}

/// What section 221 works out from: the interest paid on student loans, which Direct File asks as one
/// amount for all of them, and whether they are qualified education loans, with the rest of what it
/// requires, in one question.
fn education_loans(t: &str, facts: &Facts) -> Lines {
    let mut out: Lines = vec![];
    let paid = item(facts, "/studentLoanInterestAmount");
    if !truthy(item(facts, "/hadStudentLoanInterestPayments")) || paid.is_none() {
        return out;
    }
    out.push("".into());
    out.push("# interest paid on student loans (section 221): Direct File asks it as one amount for all of them,".into());
    out.push("# and in one question whether they are qualified education loans and the filer may take it".into());
    out.push(format!("event education_loan_interest_221({}, {}, loans) = {} on {} attested by {}",
                     t, YEAR, money(&text_of(paid)), ON, t));
    if truthy(item(facts, "/studentLoansQualify")) {
        out.push(format!("event qualified_education_loan_221({}, loans) on {} attested by {}", t, ON, t));
    }
    out
}

/// What sections 85 and 86 work out from: unemployment compensation and social security benefits;
/// and the tax-exempt interest that section 86(b)(2)(B) adds to modified adjusted gross income.
fn part_ii(t: &str, status: &str, computed: &Computed) -> Lines {
    let mut out: Lines = vec![];
    let exempt = get_or(computed, "/taxExemptInterest", "0.00");
    if exempt != "0.00" {
        out.push("# Direct File asks only the tax-exempt interest of box 8 of Form 1099-INT, not whose bond paid it".into());
        out.push("# or when the bond was issued: here a State's, issued on the year's first day, which section 103".into());
        out.push("# excludes".into());
        out.push(format!("event income_item({}, {}, interest, tax_exempt) = {} on {} attested by {}", t, YEAR, money(exempt), ON, t));
        out.push(format!("event bond_obligor_103({}, tax_exempt) = :state on {} attested by {}", t, ON, t));
        out.push(format!("event bond_issued_103({}, tax_exempt) = {}-01-01 on {} attested by {}", t, YEAR, ON, t));
    }
    let unemployment = get_or(computed, "/unemploymentCompensation", "0.00");
    if unemployment != "0.00" {
        out.push("# unemployment compensation, less what was repaid in the year (Direct File's line 7 of Schedule 1)".into());
        out.push(format!("event unemployment_compensation_85({}, {}, payers) = {} on {} attested by {}",
                         t, YEAR, money(unemployment), ON, t));
    }
    let benefits = get_or(computed, "/socialSecurityBenefits", "0.00");
    if benefits != "0.00" {
        out.push("# Direct File asks only the net benefits of box 5 of Form SSA-1099 or RRB-1099: those paid, less".into());
        out.push("# those repaid (line 6a)".into());
        if Decimal::parse(benefits).below_zero() {
            out.push(format!("event social_security_benefits_86({}, {}, ssa) = $0 on {} attested by {}", t, YEAR, ON, t));
            out.push(format!("event benefits_repaid_86({}, {}, ssa) = {} on {} attested by {}",
                             t, YEAR, money(&benefits[1..]), ON, t));
        } else {
            out.push(format!("event social_security_benefits_86({}, {}, ssa) = {} on {} attested by {}",
                             t, YEAR, money(benefits), ON, t));
        }
        if status == "marriedFilingSeparately" && get(computed, "/livedApartAllYear") == Some("true") {
            out.push(format!("event lived_apart_86({}, {}) on {} attested by {}", t, YEAR, ON, t));
        }
    }
    if !out.is_empty() {
        out.insert(0, String::new());
    }
    out
}

/// The items of income, as Direct File totals them on line 9 of Form 1040.
fn income(t: &str, computed: &Computed) -> Lines {
    let mut out: Lines = vec!["".into(), "# the items of income (Direct File's lines 1z, 2b, 5b and 8)".into()];
    for (kind, source, path) in [("compensation", "employers", "/employerIncomeSubtotal"),
                                 ("interest", "payers", "/interestIncome"),
                                 ("pensions", "payers", "/taxablePensionsAndAnnuities"),
                                 ("other", "alaska_permanent_fund", "/alaskaPfdIncome")] {
        let amount = get_or(computed, path, "0.00");
        if kind == "pensions" && amount != "0.00" {
            out.push("# the taxable part of pensions and annuities; what section 72 excludes is left out".into());
        }
        if amount != "0.00" {
            out.push(format!("event income_item({}, {}, {}, {}) = {} on {} attested by {}", t, YEAR, kind, source, money(amount), ON, t));
        }
    }
    if out.len() == 2 {                 // none: one item of nothing, so that it is nothing
        out.push(format!("event income_item({}, {}, compensation, employers) = $0 on {} attested by {}", t, YEAR, ON, t));
    }
    out
}

/// An alien, and one resident here, as section 7701(b) asks; a citizen is not stated.
fn citizenship<'a>(name: &str, at: &dyn Fn(&str) -> Option<&'a Json>) -> Result<Lines, NotYet> {
    if at("isUsCitizenFullYear") != Some(&Json::Bool(false)) {
        return Ok(vec![]);
    }
    let mut resident: Option<&Json> = at("writableUsResident");
    if resident.is_none() {
        resident = at("writableIsNoncitizenResidentFullYear");
    }
    let mut out = vec![format!("event alien({}, {}) on {} attested by {}", name, YEAR, ON, name)];
    if resident.is_none() && truthy(at("writableCitizenAtEndOfTaxYear")) {
        // a citizen by the close of the year; Direct File serves only citizens and those resident all of it
        resident = Some(&Json::Bool(true));
    }
    if truthy(resident) {
        out.push(format!("# Direct File asks only whether {} was a citizen or resident all the year: here, present", name));
        out.push("# every day".into());
        out.push(format!("event days_present({}, {}) = 366 on {} attested by {}", name, YEAR, ON, name));
    } else if resident.is_none() {
        return not_yet(format!("an alien, {}, not said to be resident or not", name));
    }
    Ok(out)
}

fn member(computed: &Computed, mid: &str, name: &str) -> bool {
    get(computed, &format!("/familyAndHousehold/#{}/{}", mid, name)) == Some("true")
}

fn kin(relationship: Option<&str>) -> Option<&'static str> {
    Some(match relationship? {
        "biologicalChild" => "son_or_daughter",
        "adoptedChild" => "adopted_child",
        "stepChild" => "stepchild",
        "fosterChild" => "foster_child",
        "grandChildOrOtherDescendantOfChild" => "descendant_of_child",
        "sibling" => "brother_or_sister",
        "childOfSibling" => "child_of_brother_or_sister",
        "parent" => "father_or_mother",
        "grandParent" => "ancestor_of_parent",
        "siblingInLaw" => "in_law",
        _ => return None,
    })
}

fn kin_of(category: &str) -> Option<&'static str> {
    Some(match category {
        "childOrDescendants" => "childRelationship",
        "siblingOrDescendants" => "siblingRelationship",
        "parentOrAncestors" => "parentalRelationship",
        "inlaws" => "inlawRelationship",
        _ => return None,
    })
}

/// The members of the household, and what section 152 asks of each, as far as Direct File asks
/// it. They are taken to live in one household, the filer's.
fn household(t: &str, status: &str, facts: &Facts, computed: &Computed) -> Result<Lines, NotYet> {
    let members = items(facts, "/familyAndHousehold");
    if members.is_empty() {
        return Ok(vec![]);
    }
    let mut out: Lines = vec!["".into(),
        "# the members of the household, and what section 152 asks of each; they live in the filer's one".into(),
        "# household".into()];
    let mut upkeep = false;
    for (n, mid) in members.iter().enumerate() {
        let p = format!("p{}", n + 1);
        let p = p.as_str();
        let at = |k: &str| item(facts, &format!("/familyAndHousehold/#{}/{}", mid, k));
        let value = |k: &str| first_value(at(k));
        let (relation, lived) = (value("relationshipCategory"), value("residencyDuration"));
        let lived = lived.as_deref();
        if relation.as_deref() == Some("parentOrAncestors") && status == "headOfHousehold"
            && member(computed, mid, "isSelectedHohQP") && !matches!(lived, Some("allYear" | "sixToElevenMonths")) {
            return not_yet("the head of a household for a parent's own household (section 2(b)(1)(B))");
        }
        if truthy(at("married")) {
            return not_yet("a married member of the household (section 2(b)(1)(A)(i)(I), 152(b)(2))");
        }
        let mut kin_name = None;
        if let Some(which) = relation.as_deref().and_then(kin_of) {
            let relationship = value(which);
            kin_name = kin(relationship.as_deref());
            if kin_name.is_none() {
                return not_yet(format!("the relationship {}, {}", shown(&relation), shown(&relationship)));
            }
        } else if relation.as_deref() != Some("notRelated") {
            return not_yet(format!("the relationship {}", shown(&relation)));
        }
        out.push(format!("# {}: {}", p, kin_name.unwrap_or("not related")));
        if let Some(born) = at("dateOfBirth").filter(|b| truthy(Some(b))) {
            out.push(format!("event born({}) = {} on {} attested by {}", p, text_of(Some(&born["date"])), ON, p));
        }
        if let Some(k) = kin_name {
            out.push(format!("event relationship_152({}, {}) = :{} on {} attested by {}", t, p, k, ON, t));
        }
        if lived == Some("allYear") {
            out.push(format!("event abode_for_year({}, home, {}, {}) on {} attested by {}", t, p, YEAR, ON, t));
        } else if lived == Some("sixToElevenMonths") {
            out.push(format!("event abode_over_half({}, home, {}, {}) on {} attested by {}", t, p, YEAR, ON, t));
        }
        out.extend(citizenship(p, &at)?);
        out.extend(released(t, p, &at, &value, lived));
        if truthy(at("fullTimeStudent")) {
            out.push(format!("# Direct File asks only whether {} was a full-time student for five months: here January to", p));
            out.push("# April and September".into());
            for m in [1, 2, 3, 4, 9] {
                out.push(format!("event full_time_student({}, {}, {}, {}) on {} attested by {}", t, p, YEAR, m, ON, t));
            }
        }
        if truthy(at("permanentTotalDisability")) {
            out.push(format!("event disabled_22e3({}, {}) on {} attested by {}", p, YEAR, ON, p));
        }
        if truthy(at("ownSupport")) {
            out.push(format!("event provides_own_support({}, {}) on {} attested by {}", p, YEAR, ON, p));
        }
        if truthy(at("writableQrSupportTest")) {
            out.push(format!("# Direct File asks only whether the filer provided more than half of {}'s support: here $501", p));
            out.push("# of $1,000".into());
            out.push(format!("event support_total({}, {}, {}) = $1,000 on {} attested by {}", t, p, YEAR, ON, t));
            out.push(format!("event support_furnished({}, {}, {}) = $501 on {} attested by {}", t, p, YEAR, ON, t));
        }
        if at("grossIncomeTest") == Some(&Json::Bool(false)) {
            out.push(format!("# Direct File asks only whether {}'s gross income was less than $5,050: here that much", p));
            out.push(format!("event income_item({}, {}, other, sources) = $5,050 on {} attested by {}", p, YEAR, ON, p));
        }
        upkeep |= truthy(at("tpPaidMostOfHomeUpkeep"));
        if member(computed, mid, "eitcQualifyingChild") {
            out.push(format!("event qualifying_child_32({}, {}, {}) on {} attested by {}", t, p, YEAR, ON, t));
            if member(computed, mid, "ssnValidForEITCCalculation") {
                out.push(format!("event listed_on_return_32({}, {}, {}) on {} attested by {}", t, p, YEAR, ON, t));
            }
        }
    }
    out.push(format!("event own_home({}, home, {}) on {} attested by {}", t, YEAR, ON, t));
    if upkeep {
        out.push("# Direct File asks only whether the filer paid most of the cost of keeping up the home".into());
        out.push(format!("event furnished_over_half({}, home, {}) on {} attested by {}", t, YEAR, ON, t));
    }
    Ok(out)
}

/// A child of parents apart whose claim one of them released to the other (section 152(e)), as
/// Direct File asks it: which of the two had the child more nights, and which released the claim.
fn released<'a>(t: &str, p: &str, at: &dyn Fn(&str) -> Option<&'a Json>, value: &dyn Fn(&str) -> Option<String>,
                lived: Option<&str>) -> Lines {
    let which = value("whichParentNotClaiming");
    let which = which.as_deref();
    if !matches!(which, Some("iDid" | "theyDid")) || !truthy(at("hasOtherBiologicalOrAdoptiveParent")) {
        return vec![];
    }
    if !truthy(at("parentalSupport"))
        || !matches!(value("parentalSituation").as_deref(), Some("divorcedOrSeparated" | "writableLivedApartLastSixMonths")) {
        return vec![];                  // (e) does not apply: whoever did not claim the child has no say
    }
    let other = format!("{}_other_parent", p);
    let other = other.as_str();
    let more = value("nightsWithTpVsOtherParent").as_deref() == Some("more");
    let mine = if more { if lived == Some("allYear") { 366 } else { 214 } } else { 100 };
    let (released_by, attached_by) = if which == Some("iDid") { (t, other) } else { (other, t) };
    vec![format!("# {}'s parents live apart and provide over half of {}'s support; Direct File asks only which of", p, p),
         format!("# them had {} more nights: here {} of 366, and the other parent the rest. One releases the", p, mine),
         "# claim to the other (Form 8332), who attaches it".into(),
         format!("event relationship_152({}, {}) = :son_or_daughter on {} attested by {}", other, p, ON, other),
         format!("event nights_with({}, {}, {}) = {} on {} attested by {}", t, p, YEAR, mine, ON, t),
         format!("event nights_with({}, {}, {}) = {} on {} attested by {}", other, p, YEAR, 366 - mine, ON, other),
         format!("event parents_apart_152e({}, {}, {}) on {} attested by {}", t, p, YEAR, ON, t),
         format!("event releases_claim_152e({}, {}, {}) on {} attested by {}", released_by, p, YEAR, ON, released_by),
         format!("event attaches_release_152e({}, {}, {}) on {} attested by {}", attached_by, p, YEAR, ON, attached_by)]
}

/// What Direct File makes of each member under section 152, and Bracton should; but not whether
/// a member without a TIN is a dependent, which Direct File asks of the exemption (section 151(e))
/// and section 152 does not, nor of a child whose parents release the claim to a taxpayer who is not
/// a parent, which is not translated.
fn household_expected(t: &str, facts: &Facts, computed: &Computed) -> Lines {
    let mut out = vec![];
    let none = serde_json::json!(["none"]);
    for (n, mid) in items(facts, "/familyAndHousehold").iter().enumerate() {
        let at = |k: &str| item(facts, &format!("/familyAndHousehold/#{}/{}", mid, k));
        for (pred, name) in [("qualifying_child", "qualifyingChild"), ("dependent", "eligibleDependent")] {
            let tin = at("tinType").filter(|v| truthy(Some(v))).and_then(|v| v.get("value"));
            if pred == "dependent" && (tin == Some(&none) || truthy(at("nonParentalSomeParentNotClaiming"))) {
                continue;
            }
            if computed.contains_key(&format!("/familyAndHousehold/#{}/{}", mid, name)) {
                let no = if member(computed, mid, name) { "" } else { "no " };
                out.push(format!("expect {}{}({}, p{}, {})", no, pred, t, n + 1, YEAR));
            }
        }
    }
    out
}

/// What section 32 asks, and what Direct File works out for it: (events, expectations).
fn eitc_facts(t: &str, facts: &Facts, computed: &Computed) -> Result<(Lines, Lines), NotYet> {
    if get(computed, "/earnedIncomeCredit").is_none() {
        return Ok((vec![], vec![]));
    }
    if ["/combatPayElection", "/eitcHadImproperClaims", "/receivedImproperClaims"].iter().any(|k| truthy(item(facts, k)))
        || facts.keys().any(|k| k.ends_with("/writableCombatPay")) {
        return Ok((vec!["".into(),
                        "# The earned income credit is not expected: combat pay, which Direct File elects to count as".into(),
                        "# earned income where that gives more, or a credit disallowed before, is not translated yet.".into()],
                   vec![]));
    }
    let mut out: Lines = vec!["".into(), "# what section 32 asks".into(),
        "# Direct File serves only those who lived all the year in a state it serves".into(),
        format!("event abode_in_us_over_half({}, {}) on {} attested by {}", t, YEAR, ON, t)];
    if get(computed, "/filersHaveValidSSNsForEitc") == Some("true") {
        out.push(format!("event tins_on_return_32({}, {}) on {} attested by {}", t, YEAR, ON, t));
    }
    if get(computed, "/failsEitcQcTest") == Some("true") {
        return not_yet("a filer who is another's qualifying child, for the earned income credit");
    }
    let separate = enum_(facts, "/filingStatus").as_deref() == Some("marriedFilingSeparately");
    if separate && get(computed, "/specialRuleForSeparatedSpouses") == Some("true") {
        out.push("# married, filing separately, and living apart from the spouse (Direct File's special rule for".into());
        out.push("# separated spouses), with a qualifying child for more than half the year".into());
        out.push(format!("event with_qualifying_child_over_half({}, {}) on {} attested by {}", t, YEAR, ON, t));
        if get(computed, "/livedApartLastSixMonths") == Some("true") {
            out.push(format!("event apart_last_six_months({}, {}) on {} attested by {}", t, YEAR, ON, t));
        }
    }
    let wages = get_or(computed, "/wages", "0.00");
    if wages != "0.00" {
        out.push(format!("event wages_includible({}, {}) = {} on {} attested by {}", t, YEAR, money(wages), ON, t));
    }
    for (kind, path) in [(":interest_dividends", "/interestIncome"), (":exempt_interest", "/taxExemptInterest")] {
        let amount = get_or(computed, path, "0.00");
        if amount != "0.00" {
            out.push(format!("event disqualified_item({}, {}, {}) = {} on {} attested by {}", t, YEAR, &kind[1..], money(amount), ON, t));
        }
    }
    let credit = get(computed, "/earnedIncomeCredit").unwrap();
    if get(computed, "/eitcQualified") == Some("true") {
        return Ok((out, vec![format!("expect credit({}, {}, sec32) = {}", t, YEAR, money(credit))]));
    }
    // Direct File does not qualify the filer. Where only the income is too much, or there is none,
    // the filer is eligible and the credit comes to nothing; otherwise there is none to come to.
    let is = |path: &str| get(computed, path) == Some("true");
    let with_child = is("/hasMoreThanZeroEitcQualifyingChildren");
    let claimable = is("/treatFilersAsDependents");
    let eligible = (with_child || (is("/filersAgeTestForEitcWithNoQC") && !claimable))
        && is("/filersHaveValidSSNsForEitc")
        && !is("/failsEitcQcTest")
        && is("/belowEitcInvestmentIncomeLimit")
        && (!separate || is("/specialRuleForSeparatedSpouses"));
    Ok((out, vec![if eligible {
        format!("expect credit({}, {}, sec32) = $0", t, YEAR)
    } else {
        format!("expect no credit({}, {}, sec32)", t, YEAR)
    }]))
}

fn read_facts(path: &Path) -> Map<String, Json> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
    let json: Json = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
    match json.get("facts") {
        Some(Json::Object(facts)) => facts.clone(),
        _ => panic!("{}: no facts", path.display()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: directfile_translate SCENARIOS COMPUTED DEST");
        std::process::exit(2);
    }
    let (scenarios, computed_dir, dest) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]), PathBuf::from(&args[3]));
    fs::create_dir_all(&dest).unwrap_or_else(|e| panic!("{}: {}", dest.display(), e));
    let mut names: Vec<String> = fs::read_dir(&scenarios).unwrap_or_else(|e| panic!("{}: {}", scenarios.display(), e))
        .map(|e| e.unwrap().file_name().into_string().expect("a file name in UTF-8"))
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    let (mut written, mut skipped) = (vec![], vec![]);
    for name in names {
        let stem = if name == ".json" { name.as_str() } else { &name[..name.len() - 5] };
        let facts = read_facts(&scenarios.join(&name));
        let computed = read_facts(&computed_dir.join(&name));
        match translate(stem, &facts, &computed) {
            Ok(text) => {
                let path = dest.join(file_name(stem));
                fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
                written.push(stem.to_string());
            }
            Err(NotYet(why)) => skipped.push((stem.to_string(), why)),
        }
    }
    println!("{} written, {} not yet", written.len(), skipped.len());
    for (stem, why) in skipped {
        println!("  {}: {}", stem, why);
    }
}
