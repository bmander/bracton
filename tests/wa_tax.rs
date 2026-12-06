//! Tests for Washington state tax code rules (Titles 82, 82A, and 83 RCW) and the WA site presets.

mod common;

use bracton::engine::{Model, Suppose};
use bracton::form;
use bracton::lang;
use common::*;
use indexmap::IndexMap;
use serde_json::{json, Value as Json};
use std::rc::Rc;

fn eval(ledger: &str) -> Model {
    let path = root().join("wa_tax_test.brac");
    let open = IndexMap::from([(path.clone(), ledger.to_string())]);
    let program = Rc::new(lang::load(&path, Some(&open)).unwrap_or_else(|e| panic!("{}", e)));
    Model::new(program, None, Suppose::new())
}

#[test]
fn wa_income_tax_resident_and_modifications() {
    let mut m = eval(r#"
ledger test "WA income tax resident with bond modifications and credits"
use rules.wa.rcw82a_04

event wa_individual_82a(alice) on 2029-04-15 attested by alice
event wa_domiciled(alice, 2028) on 2029-04-15 attested by alice
event wa_abode_in_state(alice, 2028) on 2029-04-15 attested by alice
event federal_agi(alice, 2028) = $2,000,000 on 2029-04-15 attested by alice
event federal_obligations_income(alice, 2028) = $200,000 on 2029-04-15 attested by alice
event non_wa_muni_interest(alice, 2028) = $50,000 on 2029-04-15 attested by alice
event wa_wagering_income(alice, 2028) = $100,000 on 2029-04-15 attested by alice
event wa_wagering_losses(alice, 2028) = $50,000 on 2029-04-15 attested by alice
event other_state_income_tax_paid(alice, 2028, oregon) = $15,000 on 2029-04-15 attested by alice
event other_state_fagi_sourced(alice, 2028, oregon) = $370,000 on 2029-04-15 attested by alice
"#);
    // Base income: $2,000,000 - $200,000 + $50,000 = $1,850,000
    assert_eq!(value(&mut m, "wa_base_income", &[s("alice"), int(2028)]), Holds::Value(usd("1850000")));
    // Wagering deduction: min($100,000, 90% * $50,000) = $45,000
    assert_eq!(value(&mut m, "wa_wagering_deduction", &[s("alice"), int(2028)]), Holds::Value(usd("45000")));
    // Taxable income: $1,850,000 - $45,000 - $1,000,000 = $805,000
    assert_eq!(value(&mut m, "wa_taxable_income", &[s("alice"), int(2028)]), Holds::Value(usd("805000")));
    // Tax before credits: $805,000 * 9.9% = $79,695.00
    assert_eq!(value(&mut m, "wa_income_tax_before_credits", &[s("alice"), int(2028)]), Holds::Value(usd("79695")));
    // Other-state credit: min($15,000, $79,695 * ($370,000 / $1,850,000)) = min($15,000, $15,939) = $15,000
    assert_eq!(value(&mut m, "wa_other_state_credit", &[s("alice"), int(2028), s("oregon")]), Holds::Value(usd("15000")));
    // Net WA income tax: $79,695 - $15,000 = $64,695
    assert_eq!(value(&mut m, "wa_income_tax", &[s("alice"), int(2028)]), Holds::Value(usd("64695")));
}

#[test]
fn wa_income_tax_nonresident_prorated_and_residency_exceptions() {
    let mut m = eval(r#"
ledger test "Nonresident proration and 30-day / 183-day residency rules"
use rules.wa.rcw82a_04

# bob: domiciled in WA, no WA abode, permanent abode outside WA, only 20 days in WA -> NOT resident
event wa_individual_82a(bob) on 2029-04-15 attested by bob
event wa_domiciled(bob, 2028) on 2029-04-15 attested by bob
event wa_abode_outside_state(bob, 2028) on 2029-04-15 attested by bob
event wa_days_present(bob, 2028) = 20 on 2029-04-15 attested by bob
event federal_agi(bob, 2028) = $2,000,000 on 2029-04-15 attested by bob
event wa_nonresident_base_income(bob, 2028) = $1,000,000 on 2029-04-15 attested by bob

# carol: not domiciled in WA, has WA abode, present 200 days -> resident under (8)(a)(ii)
event wa_individual_82a(carol) on 2029-04-15 attested by carol
event wa_abode_in_state(carol, 2028) on 2029-04-15 attested by carol
event wa_days_present(carol, 2028) = 200 on 2029-04-15 attested by carol
event federal_agi(carol, 2028) = $1,200,000 on 2029-04-15 attested by carol
"#);
    assert_eq!(value(&mut m, "wa_resident", &[s("bob"), int(2028)]), Holds::Nothing);
    // Prorated standard deduction: $1,000,000 * ($1,000,000 / $2,000,000) = $500,000
    assert_eq!(value(&mut m, "wa_standard_deduction", &[s("bob"), int(2028)]), Holds::Value(usd("500000")));
    assert_eq!(value(&mut m, "wa_income_tax", &[s("bob"), int(2028)]), Holds::Value(usd("49500")));

    // Carol is resident: ($1,200,000 - $1,000,000) * 9.9% = $19,800
    assert_eq!(value(&mut m, "wa_income_tax", &[s("carol"), int(2028)]), Holds::Value(usd("19800")));
}

#[test]
fn wa_capital_gains_tax_rates_surtax_and_deductions() {
    let mut m = eval(r#"
ledger test "WA capital gains tax across 2024, 2025, and 2026"
use rules.wa.rcw82_87

# 2024: $1,500,000 gain -> std ded $270,000 -> $1,230,000 taxable @ flat 7% (no surtax before 2025)
event wa_individual_82_87(dan) on 2025-04-15 attested by dan
event federal_net_ltcg(dan, 2024) = $1,500,000 on 2025-04-15 attested by dan

# 2026: $2,000,000 gain, $350,000 charitable donations -> std ded $290,000, char ded $60,000
# taxable = $1,650,000 -> 7% * $1,650,000 + 2.9% * $650,000 = $115,500 + $18,850 = $134,350
event wa_individual_82_87(eva) on 2027-04-15 attested by eva
event federal_net_ltcg(eva, 2026) = $2,000,000 on 2027-04-15 attested by eva
event cg_charitable_donations(eva, 2026) = $350,000 on 2027-04-15 attested by eva
event cg_bo_tax_paid(eva, 2026) = $4,350 on 2027-04-15 attested by eva
"#);
    assert_eq!(value(&mut m, "washington_capital_gains", &[s("dan"), int(2024)]), Holds::Value(usd("1230000")));
    assert_eq!(value(&mut m, "wa_capital_gains_tax", &[s("dan"), int(2024)]), Holds::Value(usd("86100")));

    assert_eq!(value(&mut m, "cg_charitable_deduction", &[s("eva"), int(2026)]), Holds::Value(usd("60000")));
    assert_eq!(value(&mut m, "washington_capital_gains", &[s("eva"), int(2026)]), Holds::Value(usd("1650000")));
    assert_eq!(value(&mut m, "wa_capital_gains_tax_before_credits", &[s("eva"), int(2026)]), Holds::Value(usd("134350")));
    assert_eq!(value(&mut m, "wa_capital_gains_tax", &[s("eva"), int(2026)]), Holds::Value(usd("130000")));
}

#[test]
fn wa_estate_tax_rate_schedules_and_apportionment() {
    let mut m = eval(r#"
ledger test "WA estate tax across 2025/2026 schedules and out-of-state apportionment"
use rules.wa.rcw83_100

# March 2026 death (higher 10%–35% schedule, $3,076,000 exclusion)
event estate_death_date(est_mar) = 2026-03-15 on 2026-12-01 attested by est_mar
event federal_taxable_estate(est_mar) = $12,076,000 on 2026-12-01 attested by est_mar

# Oct 2026 death (restored 10%–20% schedule, $3,000,000 exclusion), with 50% property in WA
event estate_death_date(est_oct) = 2026-10-15 on 2026-12-01 attested by est_oct
event federal_taxable_estate(est_oct) = $12,000,000 on 2026-12-01 attested by est_oct
event estate_has_out_of_state_property(est_oct) on 2026-12-01 attested by est_oct
event estate_wa_property_value(est_oct) = $6,000,000 on 2026-12-01 attested by est_oct
event estate_gross_value(est_oct) = $12,000,000 on 2026-12-01 attested by est_oct
"#);
    // est_mar: WA taxable estate = $9,000,000 -> initial tax $1,930,000
    assert_eq!(value(&mut m, "wa_taxable_estate", &[s("est_mar")]), Holds::Value(usd("9000000")));
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est_mar")]), Holds::Value(usd("1930000")));

    // est_oct: WA taxable estate = $9,000,000 -> schedule tax $1,490,000 * (6M / 12M) = $745,000
    assert_eq!(value(&mut m, "wa_estate_schedule_tax", &[s("est_oct")]), Holds::Value(usd("1490000")));
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est_oct")]), Holds::Value(usd("745000")));
}

#[test]
fn wa_site_presets_all_evaluate_to_expected_tax() {
    let code: Json = serde_json::from_str(&std::fs::read_to_string(root().join("site/state/wa/code.json")).unwrap()).unwrap();
    let presets: Json = serde_json::from_str(&std::fs::read_to_string(root().join("site/state/wa/presets.json")).unwrap()).unwrap();
    let entry = code["entry"].clone();
    let rules_dirs = code["rulesDirs"].clone();
    for p in presets.as_array().unwrap() {
        let name = p["name"].as_str().unwrap();
        let goal = &p["goal"];
        let year: i64 = goal["args"].as_array().unwrap().iter()
            .find_map(|a| a.as_str().and_then(|s| s.parse::<i64>().ok()))
            .unwrap_or(2028);
        let req = json!({
            "year": year,
            "goal": goal,
            "facts": p["facts"],
            "denied": p["denied"],
            "entry": entry,
            "rules_dirs": rules_dirs,
        });
        let raw = form::ask(&root(), &req.to_string()).unwrap_or_else(|e| panic!("{}: {}", name, e));
        let res: Json = serde_json::from_str(&raw).unwrap();
        assert!(res.get("problem").is_none(), "{}: unexpected problem: {}", name, res);
        assert_eq!(res["decided"], json!(true), "{}: not decided: {}", name, res);
        let actual = res["amount"].as_str()
            .unwrap_or_else(|| panic!("{}: expected amount, got {}", name, res));
        let expected = p["tax"].as_str().unwrap();
        // Compare normalized dollar figures ($49,500 vs $49,500.00)
        let norm_amt = |s: &str| s.trim_end_matches(".00").to_string();
        assert_eq!(norm_amt(actual), norm_amt(expected), "preset {} mismatch: full reply {}", name, res);
    }
}
