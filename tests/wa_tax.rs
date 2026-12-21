//! Tests for Washington state tax code rules (Titles 82, 82A, 83, and 84 RCW) and the WA site presets.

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

fn holds(m: &mut Model, pred: &str, args: &[bracton::values::Value]) -> bool {
    m.cell(pred, args).map(|c| !c.holding.is_empty()).unwrap_or(false)
}

#[test]
fn wa_standard_deduction_needs_spouse_status_without_an_assessment() {
    let ledger = "ledger test\nuse rules.wa.rcw84_36\n";
    let pred = "prop_ex_cdi_standard_deduction";
    let key = [s("ana"), int(2027)];
    let mut m = eval(ledger);
    assert_eq!(value(&mut m, pred, &key), Holds::Undecided);
    let mut interview = bracton::interview::Interview::new(&mut m);
    let questions = interview.questions(pred, &key.clone().map(Some));
    assert_eq!(questions.len(), 1);
    assert_eq!(&*questions[0].pred, "prop_ex_has_spouse");
    for (negative, amount) in [("not ", "7500"), ("", "15000")] {
        let mut m = eval(&format!("{ledger}event {negative}prop_ex_has_spouse(ana, 2027) on 2027-01-01 attested by ana\n"));
        assert_eq!(value(&mut m, pred, &key), Holds::Value(usd(amount)));
        let cell = m.cell(pred, &key).unwrap();
        let winner = m.winner(&cell).unwrap();
        bracton::proof::verify(&mut m, winner).unwrap();
    }
}

#[test]
fn wa_income_tax_resident_and_modifications() {
    let mut m = eval(r#"
ledger test "WA income tax resident with bond modifications and credits"
use rules.wa.rcw82a_04

event wa_taxpayer_kind(alice) = :natural_person on 2029-04-15 attested by alice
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
    assert!(holds(&mut m, "wa_individual_82a", &[s("alice")]));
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
event wa_taxpayer_kind(bob) = :natural_person on 2029-04-15 attested by bob
event wa_domiciled(bob, 2028) on 2029-04-15 attested by bob
event wa_abode_outside_state(bob, 2028) on 2029-04-15 attested by bob
event wa_days_present(bob, 2028) = 20 on 2029-04-15 attested by bob
event federal_agi(bob, 2028) = $2,000,000 on 2029-04-15 attested by bob
event nr_employment_compensation(bob, 2028) = $2,000,000 on 2029-04-15 attested by bob
event nr_wa_work_days(bob, 2028) = 100 on 2029-04-15 attested by bob
event nr_total_work_days(bob, 2028) = 200 on 2029-04-15 attested by bob

# carol: not domiciled in WA, has WA abode, present 200 days -> resident under (8)(a)(ii)
event wa_taxpayer_kind(carol) = :natural_person on 2029-04-15 attested by carol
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
fn wa_income_tax_individual_status_and_entities() {
    let mut m = eval(r#"
ledger test "WA income tax individual status rules (RCW 82A.04.010(4), 82A.04.030(1), 82A.04.520, 82A.04.560(4)(a))"
use rules.wa.rcw82a_04

# Spouses / state registered domestic partners combined as one individual: single $1M standard deduction
event wa_taxpayer_kind(couple) = :spouses_or_domestic_partners on 2029-04-15 attested by couple
event wa_domiciled(couple, 2028) on 2029-04-15 attested by couple
event wa_abode_in_state(couple, 2028) on 2029-04-15 attested by couple
event federal_agi(couple, 2028) = $1,500,000 on 2029-04-15 attested by couple

# Nonindividual entities: not individuals under RCW 82A.04.010(4), owe $0 under RCW 82A.04.030(1)
event wa_taxpayer_kind(corp) = :corporation on 2029-04-15 attested by corp
event wa_taxpayer_kind(nongrantor_trust) = :trust on 2029-04-15 attested by nongrantor_trust
event wa_taxpayer_kind(dec_estate) = :estate on 2029-04-15 attested by dec_estate
event wa_taxpayer_kind(pte_nonelect) = :pass_through_entity on 2029-04-15 attested by pte_nonelect

# Pass-through entity electing RCW 82A.04.520 tax for 2028 -> 9.90% of electing taxable income (2027 still $0)
event wa_taxpayer_kind(pte_elect) = :pass_through_entity on 2029-04-15 attested by pte_elect
event wa_pte_electing(pte_elect, 2028) on 2028-06-01 attested by pte_elect
event pte_resident_distributive_share(pte_elect, 2028) = $1,000,000 on 2029-03-15 attested by pte_elect
"#);
    assert!(holds(&mut m, "wa_individual_82a", &[s("couple")]));
    assert_eq!(value(&mut m, "wa_standard_deduction", &[s("couple"), int(2028)]), Holds::Value(usd("1000000")));
    assert_eq!(value(&mut m, "wa_income_tax", &[s("couple"), int(2028)]), Holds::Value(usd("49500")));

    for entity in ["corp", "nongrantor_trust", "dec_estate", "pte_nonelect"] {
        assert!(!holds(&mut m, "wa_individual_82a", &[s(entity)]), "{} should not be an individual", entity);
        assert_eq!(value(&mut m, "wa_income_tax", &[s(entity), int(2028)]), Holds::Value(usd("0")), "{} should owe $0", entity);
    }

    assert!(!holds(&mut m, "wa_individual_82a", &[s("pte_elect")]));
    assert!(holds(&mut m, "wa_electing_pte", &[s("pte_elect"), int(2028)]));
    assert_eq!(value(&mut m, "wa_pte_taxable_income", &[s("pte_elect"), int(2028)]), Holds::Value(usd("1000000")));
    assert_eq!(value(&mut m, "wa_income_tax", &[s("pte_elect"), int(2028)]), Holds::Value(usd("99000")));
    assert_eq!(value(&mut m, "wa_income_tax", &[s("pte_elect"), int(2027)]), Holds::Value(usd("0")));

    // Interactive interview: starting with no facts asks wa_taxpayer_kind first;
    // answering corporation resolves directly to $0 without asking individual facts.
    let code: Json = serde_json::from_str(&std::fs::read_to_string(root().join("site/state/wa/code.json")).unwrap()).unwrap();
    let entry = code["entry"].clone();
    let rules_dirs = code["rulesDirs"].clone();

    let initial_req = json!({
        "year": 2028,
        "goal": {"pred": "wa_income_tax", "args": ["you", "2028"]},
        "facts": [],
        "entry": entry,
        "rules_dirs": rules_dirs,
    });
    let initial: Json = serde_json::from_str(&form::ask(&root(), &initial_req.to_string()).unwrap()).unwrap();
    assert!(initial.get("decided").is_none(), "expected undecided initially: {}", initial);
    assert_eq!(initial["questions"][0]["pred"], json!("wa_taxpayer_kind"), "expected wa_taxpayer_kind first: {}", initial);

    let corp_req = json!({
        "year": 2028,
        "goal": {"pred": "wa_income_tax", "args": ["you", "2028"]},
        "facts": [{"pred": "wa_taxpayer_kind", "args": ["you"], "value": "corporation", "stub": false, "shown": "wa_taxpayer_kind(you)"}],
        "entry": entry,
        "rules_dirs": rules_dirs,
    });
    let corp_res: Json = serde_json::from_str(&form::ask(&root(), &corp_req.to_string()).unwrap()).unwrap();
    assert_eq!(corp_res["decided"], json!(true), "corporation should decide immediately: {}", corp_res);
    assert_eq!(corp_res["amount"], json!("$0.00"));
    assert_eq!(corp_res["questions"], json!([]), "corporation should have no follow-up questions: {}", corp_res);

    let pte_req = json!({
        "year": 2028,
        "goal": {"pred": "wa_income_tax", "args": ["you", "2028"]},
        "facts": [{"pred": "wa_taxpayer_kind", "args": ["you"], "value": "pass_through_entity", "stub": false, "shown": "wa_taxpayer_kind(you)"}],
        "entry": entry,
        "rules_dirs": rules_dirs,
    });
    let pte_res: Json = serde_json::from_str(&form::ask(&root(), &pte_req.to_string()).unwrap()).unwrap();
    assert_eq!(pte_res["decided"], json!(true), "pass-through entity defaults to $0 absent election: {}", pte_res);
    assert_eq!(pte_res["amount"], json!("$0.00"));
    assert_eq!(pte_res["questions"][0]["pred"], json!("wa_pte_electing"), "expected wa_pte_electing follow-up: {}", pte_res);

    let pte_no_req = json!({
        "year": 2028,
        "goal": {"pred": "wa_income_tax", "args": ["you", "2028"]},
        "facts": [{"pred": "wa_taxpayer_kind", "args": ["you"], "value": "pass_through_entity", "stub": false, "shown": "wa_taxpayer_kind(you)"},
                  {"pred": "wa_pte_electing", "args": ["you", "2028"], "negative": true}],
        "entry": entry,
        "rules_dirs": rules_dirs,
    });
    let pte_no_res: Json = serde_json::from_str(&form::ask(&root(), &pte_no_req.to_string()).unwrap()).unwrap();
    assert_eq!(pte_no_res["decided"], json!(true), "non-electing pass-through entity should decide to $0: {}", pte_no_res);
    assert_eq!(pte_no_res["amount"], json!("$0.00"));
    assert_eq!(pte_no_res["questions"], json!([]), "denied wa_pte_electing should clear follow-up questions: {}", pte_no_res);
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
fn wa_capital_gains_qualified_family_owned_small_business() {
    let mut m = eval(r#"
ledger test "WA capital gains: the qualified family-owned small business deduction (RCW 82.87.070)"
use rules.wa.rcw82_87

# gus: 35% family-owned, 75% by two families, held 6 years, sold to a qualified heir (no material
# participation needed), revenue $10,600,000 within the 2024 adjusted $10,790,000, 95% transferred
event wa_individual_82_87(gus) on 2025-04-15 attested by gus
event federal_net_ltcg(gus, 2024) = $1,500,000 on 2025-04-15 attested by gus
event cg_business_sale_gain(gus, 2024, mill) = $900,000 on 2025-04-15 attested by gus
event cg_business_share_sold(gus, 2024, mill) = 95% on 2025-04-15 attested by gus
event cg_business_family_share(gus, 2024, mill) = 35% on 2025-04-15 attested by gus
event cg_business_two_families_share(gus, 2024, mill) = 75% on 2025-04-15 attested by gus
event cg_business_years_held(gus, 2024, mill) = 6 on 2025-04-15 attested by gus
event cg_business_sold_to_family(gus, 2024, mill) on 2025-04-15 attested by gus
event cg_business_gross_revenue(gus, 2024, mill) = $10,600,000 on 2025-04-15 attested by gus

# ivy: only 80% of her interest sold, which is not substantially all
event wa_individual_82_87(ivy) on 2027-04-15 attested by ivy
event federal_net_ltcg(ivy, 2026) = $600,000 on 2027-04-15 attested by ivy
event cg_business_sale_gain(ivy, 2026, shop) = $400,000 on 2027-04-15 attested by ivy
event cg_business_share_sold(ivy, 2026, shop) = 80% on 2027-04-15 attested by ivy
event cg_business_family_share(ivy, 2026, shop) = 100% on 2027-04-15 attested by ivy
event cg_business_years_held(ivy, 2026, shop) = 20 on 2027-04-15 attested by ivy
event cg_business_years_participated(ivy, 2026, shop) = 10 on 2027-04-15 attested by ivy
event cg_business_gross_revenue(ivy, 2026, shop) = $2,000,000 on 2027-04-15 attested by ivy

# hal: revenue over $10,000,000, but within the 2025 adjusted cap
event wa_individual_82_87(hal) on 2026-04-15 attested by hal
event federal_net_ltcg(hal, 2025) = $1,000,000 on 2026-04-15 attested by hal
event cg_business_sale_gain(hal, 2025, foundry) = $500,000 on 2026-04-15 attested by hal
event cg_business_share_sold(hal, 2025, foundry) = 100% on 2026-04-15 attested by hal
event cg_business_family_share(hal, 2025, foundry) = 100% on 2026-04-15 attested by hal
event cg_business_years_held(hal, 2025, foundry) = 10 on 2026-04-15 attested by hal
event cg_business_years_participated(hal, 2025, foundry) = 10 on 2026-04-15 attested by hal
event cg_business_gross_revenue(hal, 2025, foundry) = $10,600,000 on 2026-04-15 attested by hal

# Beyond the table, an above-floor revenue still requires an annual cap.
event cg_business_gross_revenue(hal, 2027, foundry) = $10,600,000 on 2028-04-15 attested by hal
"#);
    // gus: $1,500,000 - $270,000 - $900,000 = $330,000 * 7% = $23,100
    assert!(holds(&mut m, "cg_qualified_family_owned_small_business", &[s("gus"), int(2024), s("mill")]));
    assert_eq!(value(&mut m, "cg_qfosb_deduction", &[s("gus"), int(2024), s("mill")]), Holds::Value(usd("900000")));
    assert_eq!(value(&mut m, "wa_capital_gains_tax", &[s("gus"), int(2024)]), Holds::Value(usd("23100")));

    // ivy: qualified, but the sale was not of substantially all: $600,000 - $290,000 = $310,000 * 7%
    assert!(holds(&mut m, "cg_qualified_family_owned_small_business", &[s("ivy"), int(2026), s("shop")]));
    assert_eq!(value(&mut m, "cg_qfosb_deduction", &[s("ivy"), int(2026), s("shop")]), Holds::Nothing);
    assert_eq!(value(&mut m, "wa_capital_gains_tax", &[s("ivy"), int(2026)]), Holds::Value(usd("21700")));

    // hal: $1,000,000 - $278,000 - $500,000 = $222,000 * 7% = $15,540
    assert_eq!(value(&mut m, "cg_qfosb_deduction", &[s("hal"), int(2025), s("foundry")]), Holds::Value(usd("500000")));
    assert_eq!(value(&mut m, "wa_capital_gains_tax", &[s("hal"), int(2025)]), Holds::Value(usd("15540")));
    // The annual cap is still unencoded for years without a published row.
    assert_eq!(value(&mut m, "cg_qfosb_revenue_within_limit", &[s("hal"), int(2027), s("foundry")]), Holds::Undecided);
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
fn wa_estate_tax_farm_and_family_business_deductions() {
    let mut m = eval(r#"
ledger test "WA estate tax: the farm deduction (RCW 83.100.046) and the family-owned business deduction (RCW 83.100.048)"
use rules.wa.rcw83_100

# A farm estate, part of it out of state
event estate_death_date(est_farm) = 2026-08-01 on 2026-12-01 attested by est_farm
event federal_taxable_estate(est_farm) = $10,000,000 on 2026-12-01 attested by est_farm
event wa_estate_farm_real_property(est_farm) = $5,000,000 on 2026-12-01 attested by est_farm
event wa_estate_farm_real_property_years(est_farm) = 8 on 2026-12-01 attested by est_farm
event wa_estate_farm_personal_property(est_farm) = $1,000,000 on 2026-12-01 attested by est_farm
event wa_estate_farm_qualified_use_property(est_farm) = $6,000,000 on 2026-12-01 attested by est_farm
event wa_estate_adjusted_gross_value(est_farm) = $10,500,000 on 2026-12-01 attested by est_farm
event wa_estate_decedent_us_person(est_farm) on 2026-12-01 attested by est_farm
event estate_has_out_of_state_property(est_farm) on 2026-12-01 attested by est_farm
event estate_wa_property_value(est_farm) = $8,000,000 on 2026-12-01 attested by est_farm
event estate_gross_value(est_farm) = $10,500,000 on 2026-12-01 attested by est_farm

# Farm real property under a quarter of the estate, deducted under (1)(c)
event estate_death_date(est_ranch) = 2025-03-01 on 2025-12-01 attested by est_ranch
event federal_taxable_estate(est_ranch) = $5,000,000 on 2025-12-01 attested by est_ranch
event wa_estate_farm_real_property(est_ranch) = $1,000,000 on 2025-12-01 attested by est_ranch
event wa_estate_farm_real_property_years(est_ranch) = 6 on 2025-12-01 attested by est_ranch
event wa_estate_farm_personal_property(est_ranch) = $1,600,000 on 2025-12-01 attested by est_ranch
event wa_estate_farm_qualified_use_property(est_ranch) = $2,600,000 on 2025-12-01 attested by est_ranch
event wa_estate_adjusted_gross_value(est_ranch) = $5,000,000 on 2025-12-01 attested by est_ranch
event wa_estate_decedent_us_person(est_ranch) on 2025-12-01 attested by est_ranch

# A family business worth more than the $3,000,000 applicable deduction amount (late 2025)
event estate_death_date(est_sep) = 2025-09-01 on 2026-06-01 attested by est_sep
event federal_taxable_estate(est_sep) = $7,000,000 on 2026-06-01 attested by est_sep
event wa_estate_separate_qtip_election(est_sep) on 2026-06-01 attested by est_sep
event wa_estate_fed_qtip_deduction(est_sep) = $250,000 on 2026-06-01 attested by est_sep
event wa_estate_wa_qtip_property(est_sep) = $500,000 on 2026-06-01 attested by est_sep
event wa_estate_qfobi_value(est_sep) = $4,000,000 on 2026-06-01 attested by est_sep
event wa_estate_qfobi_years(est_sep) = 8 on 2026-06-01 attested by est_sep
event wa_estate_qfobi_to_qualified_heir(est_sep) on 2026-06-01 attested by est_sep
event wa_estate_decedent_us_person(est_sep) on 2026-06-01 attested by est_sep

# From 2026: deducted whole at $3,000,000 or less; above that, waiting on the CPI adjustment
event estate_death_date(est_bakery) = 2026-09-01 on 2027-03-01 attested by est_bakery
event federal_taxable_estate(est_bakery) = $4,800,000 on 2027-03-01 attested by est_bakery
event wa_estate_qfobi_value(est_bakery) = $2,500,000 on 2027-03-01 attested by est_bakery
event wa_estate_qfobi_years(est_bakery) = 8 on 2027-03-01 attested by est_bakery
event wa_estate_qfobi_to_qualified_heir(est_bakery) on 2027-03-01 attested by est_bakery
event wa_estate_decedent_us_person(est_bakery) on 2027-03-01 attested by est_bakery
event estate_death_date(est_foundry) = 2026-09-01 on 2027-03-01 attested by est_foundry
event federal_taxable_estate(est_foundry) = $7,000,000 on 2027-03-01 attested by est_foundry
event wa_estate_qfobi_value(est_foundry) = $4,000,000 on 2027-03-01 attested by est_foundry
event wa_estate_qfobi_years(est_foundry) = 8 on 2027-03-01 attested by est_foundry
event wa_estate_qfobi_to_qualified_heir(est_foundry) on 2027-03-01 attested by est_foundry
event wa_estate_decedent_us_person(est_foundry) on 2027-03-01 attested by est_foundry
"#);
    // est_farm: $10,000,000 - $3,000,000 - $6,000,000 = $1,000,000 -> $100,000, times 2/4.5
    assert_eq!(value(&mut m, "wa_estate_farm_deduction", &[s("est_farm"), s("real_property")]), Holds::Value(usd("5000000")));
    assert_eq!(value(&mut m, "wa_estate_farm_deduction", &[s("est_farm"), s("personal_property")]), Holds::Value(usd("1000000")));
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est_farm")]), Holds::Value(usd("44444.44")));

    // est_ranch: fails only the quarter test, so (1)(c) deducts the real property
    assert!(!holds(&mut m, "wa_estate_farm_quarter_test", &[s("est_ranch")]));
    assert_eq!(value(&mut m, "wa_estate_farm_deduction", &[s("est_ranch"), s("real_property")]), Holds::Value(usd("1000000")));
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est_ranch")]), Holds::Value(usd("20700")));

    // est_sep: $7,250,000 - $3,000,000 - $500,000 - $3,000,000 = $750,000 * 10%
    assert_eq!(value(&mut m, "wa_estate_qtip_additions", &[s("est_sep"), s("federal_qtip")]), Holds::Value(usd("250000")));
    assert_eq!(value(&mut m, "wa_estate_qtip_deduction", &[s("est_sep"), s("wa_qtip")]), Holds::Value(usd("500000")));
    assert_eq!(value(&mut m, "wa_estate_qfobi_deduction", &[s("est_sep")]), Holds::Value(usd("3000000")));
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est_sep")]), Holds::Value(usd("75000")));

    assert_eq!(value(&mut m, "wa_estate_qfobi_deduction", &[s("est_bakery")]), Holds::Value(usd("2500000")));
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est_foundry")]), Holds::Undecided);
}

#[test]
fn wa_estate_tax_qtip_and_domestic_partner_adjustments() {
    let mut m = eval(r#"
ledger test "WA estate tax: separate WA QTIP, surviving spouse 2044 adjustment, domestic partner, and 642(g) (RCW 83.100.047)"
use rules.wa.rcw83_100

# Surviving spouse with prior separate WA QTIP election (83.100.047(3)(b))
event estate_death_date(est_surv) = 2026-09-01 on 2027-03-01 attested by est_surv
event federal_taxable_estate(est_surv) = $5,000,000 on 2027-03-01 attested by est_surv
event wa_estate_surviving_spouse_prior_wa_qtip_election(est_surv) on 2027-03-01 attested by est_surv
event wa_estate_fed_2044_inclusion(est_surv) = $1,000,000 on 2027-03-01 attested by est_surv
event wa_estate_prior_wa_qtip_property(est_surv) = $2,500,000 on 2027-03-01 attested by est_surv

# State registered domestic partner deduction (83.100.047(1)(b))
event estate_death_date(est_dp) = 2026-09-01 on 2027-03-01 attested by est_dp
event federal_taxable_estate(est_dp) = $6,000,000 on 2027-03-01 attested by est_dp
event wa_estate_domestic_partner_property(est_dp) = $2,000,000 on 2027-03-01 attested by est_dp

# IRC section 642(g) disallowed double deduction addback (83.100.047(2))
event estate_death_date(est_642g) = 2026-09-01 on 2027-03-01 attested by est_642g
event federal_taxable_estate(est_642g) = $4,000,000 on 2027-03-01 attested by est_642g
event wa_estate_642g_deductions_claimed(est_642g) = $200,000 on 2027-03-01 attested by est_642g
"#);
    assert_eq!(value(&mut m, "wa_taxable_estate", &[s("est_surv")]), Holds::Value(usd("3500000")));
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est_surv")]), Holds::Value(usd("470000")));

    assert_eq!(value(&mut m, "wa_estate_qtip_deduction", &[s("est_dp"), s("domestic_partner")]), Holds::Value(usd("2000000")));
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est_dp")]), Holds::Value(usd("100000")));

    assert_eq!(value(&mut m, "wa_estate_qtip_additions", &[s("est_642g"), s("irc_642g")]), Holds::Value(usd("200000")));
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est_642g")]), Holds::Value(usd("128000")));
}

#[test]
fn wa_capital_gains_exemptions_and_allocation() {
    let mut m = eval(r#"
ledger test "WA capital gains: RCW 82.87.050 exemptions, RCW 82.87.100(1) allocation, and RCW 82.87.020(1)(a) exempt loss addback"
use rules.wa.rcw82_87

# Entity real estate exemption with IRC section 751 reduction, and exempt real estate loss addback
event wa_individual_82_87(sam) on 2027-04-15 attested by sam
event federal_net_ltcg(sam, 2026) = $600,000 on 2027-04-15 attested by sam
event cg_sale_asset_kind(sam, 2026, llc) = :private_entity_real_estate on 2027-04-15 attested by sam
event cg_sale_gain(sam, 2026, llc) = $700,000 on 2027-04-15 attested by sam
event cg_sale_domiciled_wa_at_sale(sam, 2026, llc) on 2027-04-15 attested by sam
event cg_entity_real_estate_fmv(sam, 2026, llc) = $1,000,000 on 2027-04-15 attested by sam
event cg_entity_real_estate_basis(sam, 2026, llc) = $600,000 on 2027-04-15 attested by sam
event cg_entity_share_sold(sam, 2026, llc) = 50% on 2027-04-15 attested by sam
event cg_entity_sec751_amount(sam, 2026, llc) = $50,000 on 2027-04-15 attested by sam
event cg_sale_asset_kind(sam, 2026, lot) = :real_estate on 2027-04-15 attested by sam
event cg_sale_gain(sam, 2026, lot) = -$100,000 on 2027-04-15 attested by sam

# Non-WA domiciled entity sale with partial real estate exemption: verify no double-counting
event wa_individual_82_87(noah) on 2027-04-15 attested by noah
event federal_net_ltcg(noah, 2026) = $900,000 on 2027-04-15 attested by noah
event cg_sale_asset_kind(noah, 2026, llc_out) = :private_entity_real_estate on 2027-04-15 attested by noah
event cg_sale_gain(noah, 2026, llc_out) = $500,000 on 2027-04-15 attested by noah
event cg_entity_real_estate_fmv(noah, 2026, llc_out) = $1,000,000 on 2027-04-15 attested by noah
event cg_entity_real_estate_basis(noah, 2026, llc_out) = $600,000 on 2027-04-15 attested by noah
event cg_entity_share_sold(noah, 2026, llc_out) = 50% on 2027-04-15 attested by noah
event cg_sale_asset_kind(noah, 2026, wa_yacht) = :tangible on 2027-04-15 attested by noah
event cg_sale_gain(noah, 2026, wa_yacht) = $400,000 on 2027-04-15 attested by noah
event cg_sale_located_in_wa(noah, 2026, wa_yacht) on 2027-04-15 attested by noah

# Tangible two-year lookback: WA resident sold out-of-state painting previously in WA, not taxed elsewhere
event wa_individual_82_87(yuri) on 2027-04-15 attested by yuri
event federal_net_ltcg(yuri, 2026) = $500,000 on 2027-04-15 attested by yuri
event cg_sale_asset_kind(yuri, 2026, painting) = :tangible on 2027-04-15 attested by yuri
event cg_sale_gain(yuri, 2026, painting) = $500,000 on 2027-04-15 attested by yuri
event cg_sale_located_in_wa_prior_or_current_year(yuri, 2026, painting) on 2027-04-15 attested by yuri
event cg_sale_resident_at_sale(yuri, 2026, painting) on 2027-04-15 attested by yuri
"#);
    // sam: $600k + $100k exempt loss - $150k entity RE exemption = $550k; ($550k - $290k) * 7% = $18,200
    assert_eq!(value(&mut m, "cg_exempt_gain", &[s("sam"), int(2026), s("llc")]), Holds::Value(usd("150000")));
    assert_eq!(value(&mut m, "cg_exempt_loss", &[s("sam"), int(2026), s("lot")]), Holds::Value(usd("100000")));
    assert_eq!(value(&mut m, "adjusted_capital_gain", &[s("sam"), int(2026)]), Holds::Value(usd("550000")));
    assert_eq!(value(&mut m, "wa_capital_gains_tax", &[s("sam"), int(2026)]), Holds::Value(usd("18200")));

    // noah: $200k exempt + $300k non-WA = $500k total removed -> $400k adjusted -> ($400k - $290k) * 7% = $7,700
    assert_eq!(value(&mut m, "cg_exempt_gain", &[s("noah"), int(2026), s("llc_out")]), Holds::Value(usd("200000")));
    assert_eq!(value(&mut m, "cg_gain_not_wa", &[s("noah"), int(2026), s("llc_out")]), Holds::Value(usd("300000")));
    assert_eq!(value(&mut m, "adjusted_capital_gain", &[s("noah"), int(2026)]), Holds::Value(usd("400000")));
    assert_eq!(value(&mut m, "wa_capital_gains_tax", &[s("noah"), int(2026)]), Holds::Value(usd("7700")));

    // yuri: allocated to WA under 82.87.100(1)(a)(i)-(iii) -> ($500k - $290k) * 7% = $14,700
    assert!(holds(&mut m, "cg_sale_allocated_to_wa", &[s("yuri"), int(2026), s("painting")]));
    assert_eq!(value(&mut m, "wa_capital_gains_tax", &[s("yuri"), int(2026)]), Holds::Value(usd("14700")));
}

#[test]
fn wa_reet_graduated_controlling_interest_and_penalties() {
    let mut m = eval(r#"
ledger test "WA REET graduated tiers, 2027 adjustment, controlling interest, and trade-in credit"
use rules.wa.rcw82_45

# 2026 $4M sale: $525k*1.1% + $1M*1.28% + $1.5M*2.75% + $975k*3% = $89,075
event reet_sale_date(sale26) = 2026-12-15 on 2026-12-15 attested by sale26
event reet_consideration(sale26) = $4,000,000 on 2026-12-15 attested by sale26

# 2027 $4M sale: $551k*1.1% + $1M*1.28% + $1.5M*2.75% + $949k*3% = $88,581
event reet_sale_date(sale27) = 2027-01-15 on 2027-01-15 attested by sale27
event reet_consideration(sale27) = $4,000,000 on 2027-01-15 attested by sale27

# Controlling interest (60% over 24 months) on $1M WA real property FMV -> $11,855
event reet_sale_date(ctrl) = 2026-07-01 on 2026-07-01 attested by ctrl
event reet_controlling_interest_transfer(ctrl) on 2026-07-01 attested by ctrl
event reet_entity_share_transferred(ctrl) = 60% on 2026-07-01 attested by ctrl
event reet_transfer_span_months(ctrl) = 24 on 2026-07-01 attested by ctrl
event reet_true_fair_value(ctrl) = $1,000,000 on 2026-07-01 attested by ctrl
event reet_payment_date(ctrl) = 2026-09-15 on 2026-09-15 attested by ctrl
"#);
    assert_eq!(value(&mut m, "wa_real_estate_excise_tax", &[s("sale26")]), Holds::Value(usd("89075")));
    assert_eq!(value(&mut m, "wa_real_estate_excise_tax", &[s("sale27")]), Holds::Value(usd("88581")));
    assert_eq!(value(&mut m, "wa_real_estate_excise_tax", &[s("ctrl")]), Holds::Value(usd("11855")));
    // Paid > 2 months and <= 3 months late -> 10% penalty = $1,185.50
    assert_eq!(value(&mut m, "reet_delinquency_penalty", &[s("ctrl")]), Holds::Value(usd("1185.50")));
}

#[test]
fn wa_reet_agricultural_and_timberland_classification() {
    let mut m = eval(r#"
ledger test "WA REET agricultural land and timberland classifications (RCW 82.45.060(5))"
use rules.wa.rcw82_45

event reet_sale_date(farm) = 2026-08-01 on 2026-08-01 attested by farm
event reet_consideration(farm) = $4,000,000 on 2026-08-01 attested by farm
event reet_property_classification(farm) = :farm_and_agricultural_conservation on 2026-08-01 attested by farm

event reet_sale_date(gov_ok) = 2026-08-01 on 2026-08-01 attested by gov_ok
event reet_consideration(gov_ok) = $4,000,000 on 2026-08-01 attested by gov_ok
event reet_property_classification(gov_ok) = :gov_managed_timberland on 2026-08-01 attested by gov_ok
event reet_gov_entity_complies_timber(gov_ok) on 2026-08-01 attested by gov_ok

event reet_sale_date(gov_no) = 2026-08-01 on 2026-08-01 attested by gov_no
event reet_consideration(gov_no) = $4,000,000 on 2026-08-01 attested by gov_no
event reet_property_classification(gov_no) = :gov_managed_timberland on 2026-08-01 attested by gov_no
"#);
    assert!(holds(&mut m, "reet_agricultural_land", &[s("farm")]));
    assert_eq!(value(&mut m, "wa_real_estate_excise_tax", &[s("farm")]), Holds::Value(usd("51200")));

    assert!(holds(&mut m, "reet_timberland", &[s("gov_ok")]));
    assert_eq!(value(&mut m, "wa_real_estate_excise_tax", &[s("gov_ok")]), Holds::Value(usd("51200")));

    assert!(!holds(&mut m, "reet_timberland", &[s("gov_no")]));
    assert_eq!(value(&mut m, "wa_real_estate_excise_tax", &[s("gov_no")]), Holds::Value(usd("89075")));

    // Interactive interview: selecting gov_managed_timberland asks reet_gov_entity_complies_timber;
    // answering Yes decides flat 1.28% ($51,200).
    let code: Json = serde_json::from_str(&std::fs::read_to_string(root().join("site/state/wa/code.json")).unwrap()).unwrap();
    let entry = code["entry"].clone();
    let rules_dirs = code["rulesDirs"].clone();

    let gov_req = json!({
        "year": 2026,
        "goal": {"pred": "wa_real_estate_excise_tax", "args": ["you"]},
        "facts": [
            {"pred": "reet_sale_date", "args": ["you"], "value": "2026-08-01", "stub": false, "shown": "reet_sale_date(you)"},
            {"pred": "reet_consideration", "args": ["you"], "value": "$4,000,000", "stub": false, "shown": "reet_consideration(you)"},
            {"pred": "reet_property_classification", "args": ["you"], "value": "gov_managed_timberland", "stub": false, "shown": "reet_property_classification(you)"},
            {"pred": "reet_gov_entity_complies_timber", "args": ["you"], "value": null, "stub": false, "shown": "reet_gov_entity_complies_timber(you)"}
        ],
        "denied": [
            {"pred": "reet_controlling_interest_transfer", "pattern": ["you"]},
            {"pred": "reet_exclusion", "pattern": ["you"]},
            {"pred": "reet_true_fair_value", "pattern": ["you"]}
        ],
        "entry": entry,
        "rules_dirs": rules_dirs,
    });
    let gov_res: Json = serde_json::from_str(&form::ask(&root(), &gov_req.to_string()).unwrap()).unwrap();
    assert_eq!(gov_res["decided"], json!(true), "compliant gov timberland should decide: {}", gov_res);
    assert_eq!(gov_res["amount"], json!("$51,200.00"));
}

#[test]
fn wa_senior_property_tax_exemption_tiers() {
    let mut m = eval(r#"
ledger test "WA senior/disabled/veteran residential property tax exemption (RCW 84.36.381)"
use rules.wa.rcw84_36

event prop_ex_owns_residence(alice, 2028) on 2027-06-01 attested by alice
event prop_ex_months_occupied(alice, 2028) = 12 on 2027-06-01 attested by alice
event prop_ex_birth_date(alice) = 1959-04-10 on 2027-06-01 attested by alice
event not prop_ex_has_spouse(alice, 2028) on 2027-06-01 attested by alice
event prop_ex_federal_agi(alice, 2028) = $45,000 on 2027-06-01 attested by alice
event prop_ex_disposable_addbacks(alice, 2028) = $24,000 on 2027-06-01 attested by alice
event prop_ex_county_median_income(alice, 2028) = $120,000 on 2027-06-01 attested by alice
event prop_ex_current_assessed_value(alice, 2028) = $600,000 on 2027-06-01 attested by alice
event prop_ex_base_frozen_value(alice, 2028) = $500,000 on 2027-06-01 attested by alice
event prop_ex_local_regular_levy_per_1000(alice, 2028) = 4 on 2027-06-01 attested by alice
event prop_ex_state_school_levy_per_1000(alice, 2028) = 2.5 on 2027-06-01 attested by alice
event prop_ex_excess_levy_per_1000(alice, 2028) = 3.5 on 2027-06-01 attested by alice
"#);
    assert_eq!(value(&mut m, "wa_combined_disposable_income", &[s("alice"), int(2028)]), Holds::Value(usd("61500")));
    assert_eq!(value(&mut m, "wa_residence_exemption_tier", &[s("alice"), int(2028)]), Holds::Value(s("tier_1")));
    assert_eq!(value(&mut m, "wa_residence_exempt_regular_value", &[s("alice"), int(2028)]), Holds::Value(usd("400000")));
    assert_eq!(value(&mut m, "wa_residence_property_tax", &[s("alice"), int(2028)]), Holds::Value(usd("400")));
}

#[test]
fn wa_bo_tax_rates_surcharges_and_credits() {
    let mut m = eval(r#"
ledger test "WA B&O tax across 2026/2027 rates, service tiers, surcharges, and credits"
use rules.wa.rcw82_04

# 2026 small retailer in phaseout zone: $200k @ 0.471% = $942, max credit $660 -> credit $378 -> net $564
event bo_wa_resident_or_domiciled(shop, 2026) on 2026-12-31 attested by shop
event bo_gross(shop, 2026, retailing) = $200,000 on 2026-12-31 attested by shop

# 2027 retailer: $1M @ 0.5% = $5,000
event bo_wa_resident_or_domiciled(retail27, 2027) on 2027-12-31 attested by retail27
event bo_gross(retail27, 2027, retailing) = $1,000,000 on 2027-12-31 attested by retail27

# 2026 select advanced computing business: $2B service -> 1.5% base ($30M) + 7.5% capped at $75M = $105M
event bo_wa_resident_or_domiciled(bigtech, 2026) on 2026-12-31 attested by bigtech
event bo_advanced_computing_group(bigtech, 2026) on 2026-12-31 attested by bigtech
event bo_group_worldwide_gross_revenue(bigtech, 2026) = $50,000,000,000 on 2026-12-31 attested by bigtech
event bo_gross(bigtech, 2026, service_and_other) = $2,000,000,000 on 2026-12-31 attested by bigtech
event bo_prior_year_service_gross(bigtech, 2026) = $2,000,000,000 on 2026-12-31 attested by bigtech
"#);
    assert_eq!(value(&mut m, "wa_bo_tax", &[s("shop"), int(2026)]), Holds::Value(usd("564")));
    assert_eq!(value(&mut m, "wa_bo_tax", &[s("retail27"), int(2027)]), Holds::Value(usd("5000")));
    assert_eq!(value(&mut m, "bo_workforce_surcharge", &[s("bigtech"), int(2026)]), Holds::Value(usd("75000000")));
    assert_eq!(value(&mut m, "wa_bo_tax", &[s("bigtech"), int(2026)]), Holds::Value(usd("105000000")));
}

/// The proof of what holds for pred(args), which must check, as its lines.
fn checked_proof(m: &mut Model, pred: &str, args: &[bracton::values::Value]) -> Vec<String> {
    use bracton::proof::{render, verify, Of};
    let c = m.cell(pred, args).unwrap_or_else(|| panic!("no cell {}{:?}", pred, args));
    let w = m.winner(&c).unwrap_or_else(|| panic!("no winner for {}{:?}", pred, args));
    verify(m, w).unwrap_or_else(|e| panic!("{}{:?}: {}", pred, args, e));
    render(m, Of::Inst(w))
}

#[test]
fn wa_bo_tax_proofs_read_the_dated_tables_and_defaults() {
    let mut m = eval(r#"
ledger test "WA B&O proofs through dated rate tables, the service tiers, and values otherwise"
use rules.wa.rcw82_04

event bo_wa_resident_or_domiciled(shop, 2026) on 2026-12-31 attested by shop
event bo_gross(shop, 2026, retailing) = $200,000 on 2026-12-31 attested by shop

event bo_wa_resident_or_domiciled(hosp, 2026) on 2026-12-31 attested by hosp
event bo_hospital(hosp, 2026) on 2026-12-31 attested by hosp
event bo_gross(hosp, 2026, service_and_other) = $10,000,000 on 2026-12-31 attested by hosp
event bo_prior_year_service_gross(hosp, 2026) = $10,000,000 on 2026-12-31 attested by hosp

event bo_wa_resident_or_domiciled(cardroom, 2027) on 2027-12-31 attested by cardroom
event bo_gross(cardroom, 2027, contests_of_chance) = $1,000,000 on 2027-12-31 attested by cardroom

event bo_wa_resident_or_domiciled(bigtech, 2026) on 2026-12-31 attested by bigtech
event bo_advanced_computing_group(bigtech, 2026) on 2026-12-31 attested by bigtech
event bo_group_worldwide_gross_revenue(bigtech, 2026) = $50,000,000,000 on 2026-12-31 attested by bigtech
event bo_gross(bigtech, 2026, service_and_other) = $2,000,000,000 on 2026-12-31 attested by bigtech
"#);
    // the 2026 retail rate is the row in force until January 1, 2027; nothing stated: 12 months
    let lines = checked_proof(&mut m, "wa_bo_tax", &[s("shop"), int(2026)]);
    let has = |lines: &[String], start: &str| lines.iter().any(|l| l.trim().starts_with(start));
    assert!(has(&lines, "bo_dated_rate(retailing, ..2026-12-31) = 0.00471"), "{:#?}", lines);
    assert!(has(&lines, "bo_reporting_months(shop, 2026) = 12    [nothing stated: the value otherwise]"), "{:#?}", lines);
    assert!(has(&lines, "bo_small_business_monthly_credit(other, ..2028-12-31) = $55.00"), "{:#?}", lines);
    // a hospital's 1.5% prevails over the 2.1% tier its prior-year income would give
    assert_eq!(winner_value(&mut m, "bo_service_rate", &[s("hosp"), int(2026)]).to_string(), "3/200");
    let lines = checked_proof(&mut m, "bo_service_rate", &[s("hosp"), int(2026)]);
    assert!(lines.iter().any(|l| l.contains("prevails over")), "{:#?}", lines);
    checked_proof(&mut m, "wa_bo_tax", &[s("hosp"), int(2026)]);
    let lines = checked_proof(&mut m, "wa_bo_tax", &[s("cardroom"), int(2027)]);
    assert!(has(&lines, "bo_problem_gambling_rate(2024-07-01) = 0.0026"), "{:#?}", lines);
    let lines = checked_proof(&mut m, "wa_bo_tax", &[s("bigtech"), int(2026)]);
    assert!(has(&lines, "bo_workforce_surcharge_rate(2026-01-01) = 0.075"), "{:#?}", lines);
    assert!(has(&lines, "bo_workforce_surcharge_cap(0) = $75,000,000.00"), "{:#?}", lines);
}

#[test]
fn wa_retail_sales_tax_and_wftc() {
    let mut m = eval(r#"
ledger test "WA retail sales tax, car rental, vessel trade-in, and Working Families' Tax Credit"
use rules.wa.rcw82_08

# $100k recreational vessel with $40k trade-in -> 6.5% on $60k ($3,900) + 0.5% on $100k ($500) = $4,400
event rst_sale_date(boat) = 2026-07-01 on 2026-07-01 attested by boat
event rst_sale_kind(boat) = recreational_vessel on 2026-07-01 attested by boat
event rst_gross_consideration(boat) = $100,000 on 2026-07-01 attested by boat
event rst_tradein_value(boat) = $40,000 on 2026-07-01 attested by boat

# 2025 WFTC phaseout: MFJ, 3 children, $66,675 income -> $1,330 - $798 = $532
event wftc_wa_days(chen, 2025) = 200 on 2026-02-15 attested by chen
event wftc_filed_federal_return(chen, 2025) on 2026-02-15 attested by chen
event wftc_filing_status(chen, 2025) = married_joint on 2026-02-15 attested by chen
event wftc_qualifying_children(chen, 2025) = 3 on 2026-02-15 attested by chen
event wftc_earned_income(chen, 2025) = $66,675 on 2026-02-15 attested by chen
"#);
    assert_eq!(value(&mut m, "wa_retail_sales_tax", &[s("boat")]), Holds::Value(usd("4400")));
    assert_eq!(value(&mut m, "wa_working_families_tax_credit", &[s("chen"), int(2025)]), Holds::Value(usd("532")));
}

#[test]
fn wa_bo_matc_internal_three_step_and_external() {
    let mut m = eval(r#"
ledger test "WA B&O Multiple Activities Tax Credit (RCW 82.04.440(2)-(5))"
use rules.wa.rcw82_04

# Three-step WA extractor ($400k) -> manufacturer ($1M) -> retailer ($1M, 0.471% = $4,710):
# Before credits: $1,936 + $4,840 + $4,710 = $11,486
# (3) Ext-for-Mfg = $1,936; (2) Mfg+Ext-for-Retailing = min($4,710, $4,840 + $1,936) = $4,710
# Total MATC = $6,646 -> Net B&O = $4,840 (pays highest rate: manufacturing 0.484%)
event bo_wa_resident_or_domiciled(vert_co, 2026) on 2026-12-31 attested by vert_co
event bo_gross(vert_co, 2026, extracting) = $400,000 on 2026-12-31 attested by vert_co
event bo_gross(vert_co, 2026, manufacturing) = $1,000,000 on 2026-12-31 attested by vert_co
event bo_gross(vert_co, 2026, retailing) = $1,000,000 on 2026-12-31 attested by vert_co
event bo_matc_mfg_measure(vert_co, 2026) = $1,000,000 on 2026-12-31 attested by vert_co
event bo_matc_wa_ext_for_mfg(vert_co, 2026) = $400,000 on 2026-12-31 attested by vert_co
event bo_matc_sold_measure(vert_co, 2026, retailing) = $1,000,000 on 2026-12-31 attested by vert_co
event bo_matc_wa_mfg_for_sale(vert_co, 2026, retailing) = $1,000,000 on 2026-12-31 attested by vert_co
event bo_matc_wa_ext_for_sale(vert_co, 2026, retailing) = $400,000 on 2026-12-31 attested by vert_co

# External credit (4)(iii) capped at WA manufacturing tax ($4,840) when other-state tax is $6,000
event bo_wa_resident_or_domiciled(ext_cap, 2026) on 2026-12-31 attested by ext_cap
event bo_gross(ext_cap, 2026, manufacturing) = $1,000,000 on 2026-12-31 attested by ext_cap
event bo_matc_other_state_measure(ext_cap, 2026, manufacturing) = $1,000,000 on 2026-12-31 attested by ext_cap
event bo_matc_other_state_tax(ext_cap, 2026, manufacturing) = $6,000 on 2026-12-31 attested by ext_cap
"#);
    assert_eq!(value(&mut m, "bo_matc_mfg_credit", &[s("vert_co"), int(2026)]), Holds::Value(usd("1936")));
    assert_eq!(value(&mut m, "bo_matc_selling_credit", &[s("vert_co"), int(2026), s("retailing")]), Holds::Value(usd("4710")));
    assert_eq!(value(&mut m, "bo_matc_credit", &[s("vert_co"), int(2026)]), Holds::Value(usd("6646")));
    assert_eq!(value(&mut m, "wa_bo_tax", &[s("vert_co"), int(2026)]), Holds::Value(usd("4840")));
    assert_eq!(value(&mut m, "bo_matc_external_credit", &[s("ext_cap"), int(2026), s("manufacturing")]), Holds::Value(usd("4840")));
    assert_eq!(value(&mut m, "wa_bo_tax", &[s("ext_cap"), int(2026)]), Holds::Value(usd("0")));
}

#[test]
fn wa_income_tax_nonresident_part_year_and_elective_pte() {
    let mut m = eval(r#"
ledger test "WA income tax: nonresident sourcing (82A.04.410-460) and elective PTE (82A.04.520)"
use rules.wa.rcw82a_04

# Nonresident military pay exclusion (82A.04.410(5)): $1.5M military pay in WA -> $0 WA base
event wa_taxpayer_kind(colonel) = :natural_person on 2029-04-15 attested by colonel
event federal_agi(colonel, 2028) = $1,500,000 on 2029-04-15 attested by colonel
event nr_employment_compensation(colonel, 2028) = $1,500,000 on 2029-04-15 attested by colonel
event nr_military_wa_pay(colonel, 2028) = $1,500,000 on 2029-04-15 attested by colonel
event nr_wa_work_days(colonel, 2028) = 250 on 2029-04-15 attested by colonel
event nr_total_work_days(colonel, 2028) = 250 on 2029-04-15 attested by colonel

# Nonresident student athlete: $1.5M NIL primarily in WA + $500k rev-share (40/100 duty days = $200k)
# WA base = $1.7M; AGI = $2M -> prorated std ded = $850,000 -> taxable = $850,000 -> 9.9% = $84,150
event wa_taxpayer_kind(nil_star) = :natural_person on 2029-04-15 attested by nil_star
event federal_agi(nil_star, 2028) = $2,000,000 on 2029-04-15 attested by nil_star
event nr_student_athlete_nil_income(nil_star, 2028) = $1,500,000 on 2029-04-15 attested by nil_star
event nr_student_athlete_nil_primarily_wa(nil_star, 2028) on 2029-04-15 attested by nil_star
event nr_student_athlete_revshare(nil_star, 2028) = $500,000 on 2029-04-15 attested by nil_star
event nr_student_athlete_wa_duty_days(nil_star, 2028) = 40 on 2029-04-15 attested by nil_star
event nr_student_athlete_total_duty_days(nil_star, 2028) = 100 on 2029-04-15 attested by nil_star

# Electing PTE with net loss -> $0
event wa_taxpayer_kind(loss_llc) = :pass_through_entity on 2028-06-01 attested by loss_llc
event wa_pte_electing(loss_llc, 2028) on 2028-06-01 attested by loss_llc
event pte_resident_distributive_share(loss_llc, 2028) = -$200,000 on 2029-03-15 attested by loss_llc
"#);
    assert_eq!(value(&mut m, "wa_nonresident_base_income", &[s("colonel"), int(2028)]), Holds::Value(usd("0")));
    assert_eq!(value(&mut m, "wa_income_tax", &[s("colonel"), int(2028)]), Holds::Value(usd("0")));
    assert_eq!(value(&mut m, "wa_nonresident_base_income", &[s("nil_star"), int(2028)]), Holds::Value(usd("1700000")));
    assert_eq!(value(&mut m, "wa_standard_deduction", &[s("nil_star"), int(2028)]), Holds::Value(usd("850000")));
    assert_eq!(value(&mut m, "wa_income_tax", &[s("nil_star"), int(2028)]), Holds::Value(usd("84150")));
    assert_eq!(value(&mut m, "wa_income_tax", &[s("loss_llc"), int(2028)]), Holds::Value(usd("0")));
}

#[test]
fn wa_wftc_eligibility_itin_mfs_age_investment_and_disqualifiers() {
    let mut m = eval(r#"
ledger test "WA WFTC statutory eligibility rules (RCW 82.08.0206(2)(a), (4)(a)(v))"
use rules.wa.rcw82_08

# Valid ITIN + MFS in 2025, 1 child, $35,000 income, $11,950 investment income (exact limit) -> $660
event wftc_wa_days(itin_ok, 2025) = 200 on 2026-02-15 attested by itin_ok
event wftc_filed_federal_return(itin_ok, 2025) on 2026-02-15 attested by itin_ok
event wftc_uses_itin(itin_ok, 2025) on 2026-02-15 attested by itin_ok
event wftc_filing_status(itin_ok, 2025) = married_separate on 2026-02-15 attested by itin_ok
event wftc_qualifying_children(itin_ok, 2025) = 1 on 2026-02-15 attested by itin_ok
event wftc_earned_income(itin_ok, 2025) = $35,000 on 2026-02-15 attested by itin_ok
event wftc_investment_income(itin_ok, 2025) = $11,950 on 2026-02-15 attested by itin_ok

# MFJ 0 children where claimant is 22 but spouse is 27 -> qualifies via spouse age -> $335
event wftc_wa_days(young_couple, 2025) = 365 on 2026-02-15 attested by young_couple
event wftc_filed_federal_return(young_couple, 2025) on 2026-02-15 attested by young_couple
event wftc_filing_status(young_couple, 2025) = married_joint on 2026-02-15 attested by young_couple
event wftc_qualifying_children(young_couple, 2025) = 0 on 2026-02-15 attested by young_couple
event wftc_birth_date(young_couple) = 2003-04-01 on 2026-02-15 attested by young_couple
event wftc_spouse_birth_date(young_couple) = 1998-04-01 on 2026-02-15 attested by young_couple
event wftc_earned_income(young_couple, 2025) = $20,000 on 2026-02-15 attested by young_couple

# Deceased claimant -> disqualified under 82.08.0206(4)(a)(v) -> $0
event wftc_wa_days(deceased, 2025) = 365 on 2026-02-15 attested by deceased
event wftc_filed_federal_return(deceased, 2025) on 2026-02-15 attested by deceased
event wftc_filing_status(deceased, 2025) = single_or_other on 2026-02-15 attested by deceased
event wftc_qualifying_children(deceased, 2025) = 1 on 2026-02-15 attested by deceased
event wftc_earned_income(deceased, 2025) = $25,000 on 2026-02-15 attested by deceased
event wftc_deceased_claimant(deceased, 2025) on 2026-02-15 attested by deceased
"#);
    assert!(holds(&mut m, "wftc_eligible", &[s("itin_ok"), int(2025)]));
    assert_eq!(value(&mut m, "wa_working_families_tax_credit", &[s("itin_ok"), int(2025)]), Holds::Value(usd("660")));
    assert!(holds(&mut m, "wftc_eligible", &[s("young_couple"), int(2025)]));
    assert_eq!(value(&mut m, "wa_working_families_tax_credit", &[s("young_couple"), int(2025)]), Holds::Value(usd("335")));
    assert!(!holds(&mut m, "wftc_eligible", &[s("deceased"), int(2025)]));
    assert_eq!(value(&mut m, "wa_working_families_tax_credit", &[s("deceased"), int(2025)]), Holds::Value(usd("0")));
}

#[test]
fn wa_public_utility_tax_schedules_and_low_density() {
    let mut m = eval(r#"
ledger test "WA public utility tax schedules, 7% surtax, and low-density deduction"
use rules.wa.rcw82_16

# Water $1M * 4.7% * 1.07 = $50,290
event put_gross(water_co, 2026, water_distribution) = $1,000,000 on 2026-12-31 attested by water_co

# Rural PUD with low-density deduction ($400k) -> $4.6M * 3.8734% = $178,176.40
event put_gross(pud, 2026, light_and_power) = $5,000,000 on 2026-12-31 attested by pud
event put_wholesale_power_cost(pud, 2026) = $2,000,000 on 2026-12-31 attested by pud
event put_customers_per_mile(pud, 2026) = 4 on 2026-12-31 attested by pud
event put_avg_retail_electric_rate(pud, 2026) = 12 on 2026-12-31 attested by pud
event put_state_avg_electric_rate(pud, 2026) = 10 on 2026-12-31 attested by pud
"#);
    assert_eq!(value(&mut m, "wa_public_utility_tax", &[s("water_co"), int(2026)]), Holds::Value(usd("50290")));
    assert_eq!(value(&mut m, "wa_public_utility_tax", &[s("pud"), int(2026)]), Holds::Value(usd("178176.40")));
}

#[test]
fn wa_use_tax_luxury_vehicles_credits_and_gas() {
    let mut m = eval(r#"
ledger test "WA use tax: luxury motor vehicle, motor home temporary exemption, out-of-state credit, and brokered gas"
use rules.wa.rcw82_12

# FY 2026 luxury car with trade-in: $140k - $30k = $110k -> 6.5% ($7,150) + 0.5% ($550) + 8% on $40k ($3,200) = $10,900
event use_date(lux) = 2026-04-15 on 2026-04-15 attested by lux
event use_item_kind(lux) = motor_vehicle on 2026-04-15 attested by lux
event use_purchase_price(lux) = $140,000 on 2026-04-15 attested by lux
event use_tradein_value(lux) = $30,000 on 2026-04-15 attested by lux

# Motor home Oct 2026: exempt from 8% luxury tax (82.12.818(3)(c)) -> 7% * $150k = $10,500
event use_date(rv) = 2026-10-01 on 2026-10-01 attested by rv
event use_item_kind(rv) = motor_home on 2026-10-01 attested by rv
event use_purchase_price(rv) = $150,000 on 2026-10-01 attested by rv

# Idaho equipment with 6% credit: $10k * 6.5% ($650) - $600 = $50
event use_date(equip) = 2026-05-01 on 2026-05-01 attested by equip
event use_item_kind(equip) = general on 2026-05-01 attested by equip
event use_purchase_price(equip) = $10,000 on 2026-05-01 attested by equip
event use_other_jurisdiction_tax_paid(equip) = $600 on 2026-05-01 attested by equip

# Brokered natural gas: $500k * 3.852% ($19,260) - $5,000 other-state tax = $14,260
event use_date(gas) = 2026-06-01 on 2026-06-01 attested by gas
event use_item_kind(gas) = brokered_natural_gas on 2026-06-01 attested by gas
event use_purchase_price(gas) = $500,000 on 2026-06-01 attested by gas
event use_other_jurisdiction_tax_paid(gas) = $5,000 on 2026-06-01 attested by gas
"#);
    assert_eq!(value(&mut m, "use_luxury_vehicle_tax", &[s("lux")]), Holds::Value(usd("3200")));
    assert_eq!(value(&mut m, "wa_use_tax", &[s("lux")]), Holds::Value(usd("10900")));
    assert_eq!(value(&mut m, "wa_use_tax", &[s("rv")]), Holds::Value(usd("10500")));
    assert_eq!(value(&mut m, "wa_use_tax", &[s("equip")]), Holds::Value(usd("50")));
    assert_eq!(value(&mut m, "wa_use_tax", &[s("gas")]), Holds::Value(usd("14260")));
}

#[test]
fn wa_leasehold_excise_tax_splits_credits_and_exemptions() {
    let mut m = eval(r#"
ledger test "WA leasehold excise tax: 12.84% rate, city/county credit split, product lease, and state university credit"
use rules.wa.rcw82_29a

# Port lease $100k with 6% county and 4% city -> city $4k, county $2k, state $6,840, total $12,840
event let_cash_rent(port, 2026) = $100,000 on 2026-12-31 attested by port
event let_county_rate(port, 2026) = 6% on 2026-12-31 attested by port
event let_city_rate(port, 2026) = 4% on 2026-12-31 attested by port

# Product lease $10k -> gross $1,284 - 33% credit ($423.72) = $860.28
event let_cash_rent(farm, 2026) = $10,000 on 2026-12-31 attested by farm
event let_product_lease(farm, 2026) on 2026-12-31 attested by farm

# State university parcel $20M, $2M rent, $9/$1k levy -> gross $256,800 capped to $180,000
event let_cash_rent(univ, 2026) = $2,000,000 on 2026-12-31 attested by univ
event let_state_university_parcel(univ, 2026) on 2026-12-31 attested by univ
event let_parcel_market_value(univ, 2026) = $20,000,000 on 2026-12-31 attested by univ
event let_consolidated_levy_per_1000(univ, 2026) = 9 on 2026-12-31 attested by univ
"#);
    assert_eq!(value(&mut m, "let_city_tax_share", &[s("port"), int(2026)]), Holds::Value(usd("4000")));
    assert_eq!(value(&mut m, "let_county_tax_share", &[s("port"), int(2026)]), Holds::Value(usd("2000")));
    assert_eq!(value(&mut m, "let_state_tax_share", &[s("port"), int(2026)]), Holds::Value(usd("6840")));
    assert_eq!(value(&mut m, "wa_leasehold_excise_tax", &[s("port"), int(2026)]), Holds::Value(usd("12840")));
    assert_eq!(value(&mut m, "wa_leasehold_excise_tax", &[s("farm"), int(2026)]), Holds::Value(usd("860.28")));
    assert_eq!(value(&mut m, "wa_leasehold_excise_tax", &[s("univ"), int(2026)]), Holds::Value(usd("180000")));
}

#[test]
fn wa_local_reet_buyer_seller_split_and_combined() {
    let mut m = eval(r#"
ledger test "WA local REET (ch. 82.46) integrated with state REET (ch. 82.45)"
use rules.wa.rcw82_46

# $1M San Juan County sale: REET 1 (0.25%) + REET 2 (0.25%) + 1% conservation (buyer) + 0.5% housing (50/50)
event reet_sale_date(sj) = 2026-07-01 on 2026-07-01 attested by sj
event reet_consideration(sj) = $1,000,000 on 2026-07-01 attested by sj
event local_reet1_rate(sj) = 0.25% on 2026-07-01 attested by sj
event local_reet2_rate(sj) = 0.25% on 2026-07-01 attested by sj
event local_reet_conservation_rate(sj) = 1% on 2026-07-01 attested by sj
event local_reet_affordable_housing_imposed(sj) on 2026-07-01 attested by sj
event local_reet_conservation_max_by_2003(sj) on 2026-07-01 attested by sj
"#);
    assert_eq!(value(&mut m, "wa_local_reet_seller", &[s("sj")]), Holds::Value(usd("7500")));
    assert_eq!(value(&mut m, "wa_local_reet_buyer", &[s("sj")]), Holds::Value(usd("12500")));
    assert_eq!(value(&mut m, "wa_local_real_estate_excise_tax", &[s("sj")]), Holds::Value(usd("20000")));
    assert_eq!(value(&mut m, "wa_combined_real_estate_excise_tax", &[s("sj")]), Holds::Value(usd("31855")));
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
        assert!(p.get("denied").is_none());
        let year: i64 = goal["args"].as_array().unwrap().iter()
            .find_map(|a| a.as_str().and_then(|s| s.parse::<i64>().ok()))
            .unwrap_or(2028);
        let req = json!({
            "year": year,
            "goal": goal,
            "facts": p["facts"],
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

/// The proof of what holds for pred(args), checked, as its lines, trimmed.
fn trimmed_proof(m: &mut Model, pred: &str, args: &[bracton::values::Value]) -> Vec<String> {
    let c = m.cell(pred, args).unwrap_or_else(|| panic!("no cell {}{:?}", pred, args));
    let w = m.winner(&c).unwrap_or_else(|| panic!("no winner for {}{:?}", pred, args));
    bracton::proof::verify(m, w).unwrap_or_else(|e| panic!("{}{:?}: {}", pred, args, e));
    bracton::proof::render(m, bracton::proof::Of::Inst(w)).iter().map(|l| l.trim().to_string()).collect()
}

#[test]
fn wa_proofs_through_tables_of_ranges_marginal_rates_and_values_otherwise() {
    let mut m = eval(r#"
ledger test "estate, REET and use tax proofs that read tables of ranges, apply rates a slice at a time, and take values otherwise"
use rules.wa.rcw83_100
use rules.wa.rcw82_46
use rules.wa.rcw82_12

event estate_death_date(est) = 2025-09-01 on 2026-06-01 attested by est
event federal_taxable_estate(est) = $5,500,000 on 2026-06-01 attested by est

event reet_sale_date(sale) = 2026-07-01 on 2026-07-01 attested by sale
event reet_consideration(sale) = $1,000,000 on 2026-07-01 attested by sale
event local_reet_conservation_rate(sale) = 1% on 2026-07-01 attested by sale
event local_reet_affordable_housing_imposed(sale) on 2026-07-01 attested by sale
event local_reet_conservation_max_by_2003(sale) on 2026-07-01 attested by sale

event use_date(car) = 2026-08-15 on 2026-08-15 attested by car
event use_item_kind(car) = motor_vehicle on 2026-08-15 attested by car
event use_purchase_price(car) = $150,000 on 2026-08-15 attested by car
"#);
    // $5,500,000 - $3,000,000 = $2,500,000 under table (ii): $100,000 + $150,000 + 17% of $500,000
    assert_eq!(value(&mut m, "wa_estate_tax", &[s("est")]), Holds::Value(usd("335000")));
    let lines = trimmed_proof(&mut m, "wa_estate_schedule_tax", &[s("est")]);
    let parts: Vec<&str> = lines.iter().map(|l| l.as_str()).filter(|l| l.starts_with('$') && l.contains(" above ")).collect();
    assert_eq!(parts, vec!["$1,000,000.00 above $0.00 at 0.1 = $100,000.00",
                           "$1,000,000.00 above $1,000,000.00 at 0.15 = $150,000.00",
                           "$500,000.00 above $2,000,000.00 at 0.17 = $85,000.00"], "{:#?}", lines);
    assert!(lines.iter().any(|l| l.starts_with("wa_estate_exclusion_amount(2025-07-01..2025-12-31) = $3,000,000.00")), "{:#?}", lines);
    assert!(lines.iter().any(|l| l.starts_with("wa_estate_qfobi_deduction(est) = $0.00")
                                 && l.ends_with("[nothing concluded: the value otherwise]")), "{:#?}", lines);

    // $525,000 at 1.1% ($5,775) and $475,000 at 1.28% ($6,080)
    assert_eq!(value(&mut m, "reet_tax_before_credits", &[s("sale")]), Holds::Value(usd("11855")));
    let lines = trimmed_proof(&mut m, "reet_tax_before_credits", &[s("sale")]);
    let parts: Vec<&str> = lines.iter().map(|l| l.as_str()).filter(|l| l.starts_with('$') && l.contains(" above ")).collect();
    assert_eq!(parts, vec!["$525,000.00 above $0.00 at 0.011 = $5,775.00",
                           "$475,000.00 above $525,000.00 at 0.0128 = $6,080.00"], "{:#?}", lines);

    // the purchaser's share of the affordable housing tax, not stated, is one-half; REET 1, not
    // imposed, comes to nothing
    assert_eq!(value(&mut m, "wa_local_reet_buyer", &[s("sale")]), Holds::Value(usd("12500")));
    let lines = trimmed_proof(&mut m, "wa_local_reet_buyer", &[s("sale")]);
    assert!(lines.iter().any(|l| l.starts_with("local_reet_affordable_housing_buyer_share(sale) = 0.5")
                                 && l.ends_with("[nothing stated: the value otherwise]")), "{:#?}", lines);
    assert_eq!(value(&mut m, "wa_local_reet_seller", &[s("sale")]), Holds::Value(usd("2500")));
    let lines = trimmed_proof(&mut m, "wa_local_reet_seller", &[s("sale")]);
    assert!(lines.iter().any(|l| l.starts_with("local_reet1_tax(sale) = $0.00")
                                 && l.ends_with("[nothing concluded: the value otherwise]")), "{:#?}", lines);

    // August 2026 is in fiscal year 2027: 8% of $150,000 - $102,000
    assert_eq!(value(&mut m, "use_luxury_vehicle_tax", &[s("car")]), Holds::Value(usd("3840")));
    let lines = trimmed_proof(&mut m, "use_luxury_vehicle_tax", &[s("car")]);
    assert!(lines.iter().any(|l| l.starts_with("use_luxury_vehicle_deduction(2026-07-01..2027-06-30) = $102,000.00")), "{:#?}", lines);
}

#[test]
fn wa_solid_waste_and_litter_taxes() {
    let mut m = eval(r#"
ledger test "WA solid waste collection tax (ch. 82.18) and litter tax (ch. 82.19)"
use rules.wa.rcw82_18
use rules.wa.rcw82_19

# Solid waste: $500 service billed 2026-06-01 -> $18 tax, due 2026-06-26, $10 partial payment goes to tax
event swct_consideration(bin) = $500 on 2026-06-01 attested by bin
event swct_billing_date(bin) = 2026-06-01 on 2026-06-01 attested by bin
event swct_partial_remittance(bin) = $10 on 2026-06-15 attested by bin
event swct_state_receipt_date(bin) = 2026-07-15 on 2026-07-15 attested by bin

# Certified inter-collector transfer -> $0; recycling -> $0
event swct_consideration(xfer) = $5,000 on 2026-06-01 attested by xfer
event swct_inter_collector_transfer(xfer) on 2026-06-01 attested by xfer
event swct_dor_certified_collector(xfer) on 2026-06-01 attested by xfer

# Litter tax: winery $10M manufactured, $6M exported -> $4M * 0.015% = $600; caterer disposable -> taxable
event litter_gross(winery, 2026, manufacturer, wine) = $10,000,000 on 2026-12-31 attested by winery
event litter_exempt_amount(winery, 2026, manufacturer, wine, out_of_state) = $6,000,000 on 2026-12-31 attested by winery
event litter_gross(pizza, 2026, retailer, food) = $400,000 on 2026-12-31 attested by pizza
event litter_exempt_amount(pizza, 2026, retailer, food, caterer_nonsingle_use) = $400,000 on 2026-12-31 attested by pizza
event litter_caterer_uses_disposable_or_delivery_bag(pizza, 2026, food) on 2026-12-31 attested by pizza
"#);
    assert_eq!(value(&mut m, "wa_solid_waste_collection_tax", &[s("bin")]), Holds::Value(usd("18")));
    assert_eq!(value(&mut m, "swct_tax_applied_from_remittance", &[s("bin")]), Holds::Value(usd("10")));
    assert_eq!(value(&mut m, "swct_deposit_public_works", &[s("bin")]), Holds::Value(usd("18")));
    assert_eq!(value(&mut m, "wa_solid_waste_collection_tax", &[s("xfer")]), Holds::Value(usd("0")));
    assert_eq!(value(&mut m, "wa_litter_tax", &[s("winery"), int(2026)]), Holds::Value(usd("600")));
    assert_eq!(value(&mut m, "wa_litter_tax", &[s("pizza"), int(2026)]), Holds::Value(usd("60")));
    checked_proof(&mut m, "wa_solid_waste_collection_tax", &[s("bin")]);
    checked_proof(&mut m, "wa_litter_tax", &[s("winery"), int(2026)]);
}

#[test]
fn wa_watercraft_and_heavy_equipment_rental_taxes() {
    let mut m = eval(r#"
ledger test "WA watercraft excise tax (ch. 82.49) and heavy equipment rental tax (ch. 82.51)"
use rules.wa.rcw82_49
use rules.wa.rcw82_51

# 35-foot yacht: DOR appraisal ($240k) overrides purchase price ($50k) -> $1,200 ($300 derelict / $900 general)
event vessel_length_feet(yacht) = 35 on 2026-06-01 attested by yacht
event vessel_purchase_price(yacht) = $50,000 on 2026-06-01 attested by yacht
event vessel_dor_appraised_value(yacht) = $240,000 on 2026-06-01 attested by yacht
event vessel_unregistered_violation_number(yacht) = 3 on 2026-06-01 attested by yacht

# 15-foot dinghy exempt under 82.49.020(3)
event vessel_length_feet(dinghy) = 15 on 2026-06-01 attested by dinghy
event vessel_purchase_price(dinghy) = $25,000 on 2026-06-01 attested by dinghy

# Heavy equipment rental: $20k WA rental -> $250 ($125 MVF / $125 multimodal); interstate delivery -> $0
event hert_contract_date(excavator) = 2026-05-01 on 2026-05-01 attested by excavator
event hert_rental_price(excavator) = $20,000 on 2026-05-01 attested by excavator
event hert_contract_date(export) = 2026-05-01 on 2026-05-01 attested by export
event hert_rental_price(export) = $20,000 on 2026-05-01 attested by export
event hert_sourcing(export) = wa_location_out_of_state_delivery on 2026-05-01 attested by export
"#);
    assert_eq!(value(&mut m, "wa_watercraft_excise_tax", &[s("yacht")]), Holds::Value(usd("1200")));
    assert_eq!(value(&mut m, "vessel_derelict_account_deposit", &[s("yacht")]), Holds::Value(usd("300")));
    assert_eq!(value(&mut m, "vessel_general_fund_deposit", &[s("yacht")]), Holds::Value(usd("900")));
    assert_eq!(value(&mut m, "vessel_unregistered_penalty", &[s("yacht")]), Holds::Value(usd("400")));
    assert_eq!(value(&mut m, "wa_watercraft_excise_tax", &[s("dinghy")]), Holds::Value(usd("0")));
    assert_eq!(value(&mut m, "wa_heavy_equipment_rental_tax", &[s("excavator")]), Holds::Value(usd("250")));
    assert_eq!(value(&mut m, "hert_motor_vehicle_fund_deposit", &[s("excavator")]), Holds::Value(usd("125")));
    assert_eq!(value(&mut m, "hert_multimodal_account_deposit", &[s("excavator")]), Holds::Value(usd("125")));
    assert_eq!(value(&mut m, "wa_heavy_equipment_rental_tax", &[s("export")]), Holds::Value(usd("0")));
    let lines = checked_proof(&mut m, "vessel_fair_market_value", &[s("yacht")]);
    assert!(lines.iter().any(|l| l.contains("prevails over")), "{:#?}", lines);
    checked_proof(&mut m, "wa_heavy_equipment_rental_tax", &[s("excavator")]);
}

#[test]
fn wa_veteran_widow_grant_and_destroyed_property_abatement() {
    let mut m = eval(r#"
ledger test "WA veteran widow grant (ch. 84.39) and destroyed property abatement (ch. 84.70)"
use rules.wa.rcw84_39
use rules.wa.rcw84_70

# 2026 Tier 2 veteran widow: $250k home, $70k exempt under 84.36 -> $80k assisted under 84.39 @ $7/$1k = $560 grant
event prop_ex_owns_residence(helen, 2026) on 2026-03-01 attested by helen
event prop_ex_months_occupied(helen, 2026) = 12 on 2026-03-01 attested by helen
event prop_ex_birth_date(helen) = 1960-05-01 on 2026-03-01 attested by helen
event prop_ex_federal_agi(helen, 2026) = $55,000 on 2026-03-01 attested by helen
event prop_ex_county_median_income(helen, 2026) = $100,000 on 2026-03-01 attested by helen
event prop_ex_current_assessed_value(helen, 2026) = $250,000 on 2026-03-01 attested by helen
event prop_ex_local_regular_levy_per_1000(helen, 2026) = 5 on 2026-03-01 attested by helen
event prop_ex_state_school_part_one_levy_per_1000(helen, 2026) = 2 on 2026-03-01 attested by helen
event vet_widow_qualifying_cause(helen, 2026) = service_connected_death on 2026-03-01 attested by helen

# Destroyed property: leap-year 2024 flood on July 1 (183/366 days), $200k loss @ $12/$1k = $1,200 abatement
event dp_destruction_date(flood) = 2024-07-01 on 2024-08-01 attested by flood
event dp_cause(flood) = natural_disaster_declared_area on 2024-08-01 attested by flood
event dp_value_before(flood) = $400,000 on 2024-08-01 attested by flood
event dp_value_after(flood) = $200,000 on 2024-08-01 attested by flood
event dp_levy_rate_per_1000(flood) = 12 on 2024-08-01 attested by flood
event dp_single_family_dwelling(flood) on 2024-08-01 attested by flood
event dp_same_owner_or_relative(flood) on 2024-08-01 attested by flood
event dp_improvement_value(flood) = $250,000 on 2025-01-15 attested by flood
event dp_improvement_app_date(flood) = 2025-01-15 on 2025-01-15 attested by flood
event dp_construction_start_date(flood) = 2025-02-01 on 2025-02-01 attested by flood
"#);
    assert_eq!(value(&mut m, "vet_widow_assisted_valuation", &[s("helen"), int(2026)]), Holds::Value(usd("80000")));
    assert_eq!(value(&mut m, "wa_veteran_widow_property_tax_grant", &[s("helen"), int(2026)]), Holds::Value(usd("560")));
    assert_eq!(value(&mut m, "wa_veteran_widow_net_property_tax", &[s("helen"), int(2026)]), Holds::Value(usd("700")));
    assert_eq!(value(&mut m, "wa_destroyed_property_value_reduction", &[s("flood")]), Holds::Value(usd("200000")));
    assert_eq!(value(&mut m, "wa_destroyed_property_tax_abatement", &[s("flood")]), Holds::Value(usd("1200")));
    assert_eq!(value(&mut m, "wa_disaster_improvement_exemption", &[s("flood")]), Holds::Value(usd("200000")));
    checked_proof(&mut m, "wa_veteran_widow_property_tax_grant", &[s("helen"), int(2026)]);
    checked_proof(&mut m, "wa_destroyed_property_tax_abatement", &[s("flood")]);
}

#[test]
fn wa_oil_spill_and_enhanced_food_fish_taxes() {
    let mut m = eval(r#"
ledger test "WA oil spill taxes (ch. 82.23B) and enhanced food fish tax (ch. 82.27)"
use rules.wa.rcw82_23b
use rules.wa.rcw82_27

# Oil spill: 420,000 gallons (10,000 bbl) petroleum product at bulk terminal, 2,000 exported, 1,000 nonfuel -> $350
event oil_spill_receipt_date(rail) = 2026-06-15 on 2026-06-15 attested by rail
event oil_spill_substance(rail) = petroleum_product on 2026-06-15 attested by rail
event oil_spill_terminal_kind(rail) = bulk_oil_terminal on 2026-06-15 attested by rail
event oil_spill_gallons(rail) = 420,000 on 2026-06-15 attested by rail
event oil_spill_exported_barrels(rail) = 2,000 on 2026-06-15 attested by rail
event oil_spill_nonfuel_barrels(rail) = 1,000 on 2026-06-15 attested by rail

# Suspended response tax (> $9M balance after taxed prior quarter): 50,000 bbl -> $0 response, $2,000 admin
event oil_spill_receipt_date(susp) = 2026-06-15 on 2026-06-15 attested by susp
event oil_spill_barrels(susp) = 50,000 on 2026-06-15 attested by susp
event oil_spill_ofm_quarterly_balance(susp) = $9,500,000 on 2026-06-15 attested by susp

# Enhanced food fish: $100k ocean Chinook salmon -> 6.25% * 1.07 = $6,687.50 ($5,617.50 general / $1,070 wildlife)
event fish_species(ocean) = ocean_columbia_chinook_coho_chum on 2026-08-01 attested by ocean
event fish_landing_value(ocean) = $100,000 on 2026-08-01 attested by ocean
"#);
    assert_eq!(value(&mut m, "oil_spill_measured_barrels", &[s("rail")]), Holds::Value(int(10000)));
    assert_eq!(value(&mut m, "wa_oil_spill_response_tax", &[s("rail")]), Holds::Value(usd("70")));
    assert_eq!(value(&mut m, "wa_oil_spill_admin_tax", &[s("rail")]), Holds::Value(usd("280")));
    assert_eq!(value(&mut m, "wa_oil_spill_tax", &[s("rail")]), Holds::Value(usd("350")));
    assert_eq!(value(&mut m, "wa_oil_spill_response_tax", &[s("susp")]), Holds::Value(usd("0")));
    assert_eq!(value(&mut m, "wa_oil_spill_tax", &[s("susp")]), Holds::Value(usd("2000")));
    assert_eq!(value(&mut m, "wa_enhanced_food_fish_tax", &[s("ocean")]), Holds::Value(usd("6687.50")));
    assert_eq!(value(&mut m, "fish_max_seller_deduction", &[s("ocean")]), Holds::Value(usd("3343.75")));
    assert_eq!(value(&mut m, "fish_general_fund_deposit", &[s("ocean")]), Holds::Value(usd("5617.50")));
    assert_eq!(value(&mut m, "fish_wildlife_account_deposit", &[s("ocean")]), Holds::Value(usd("1070")));
    checked_proof(&mut m, "wa_oil_spill_tax", &[s("rail")]);
    checked_proof(&mut m, "wa_enhanced_food_fish_tax", &[s("ocean")]);
}

#[test]
fn wa_aircraft_and_noncommercial_aircraft_taxes() {
    let mut m = eval(r#"
ledger test "WA aircraft excise tax (ch. 82.48) and noncommercial aircraft luxury tax (ch. 82.48A)"
use rules.wa.rcw82_48
use rules.wa.rcw82_48a

# 2027 single-engine fixed wing first registered in July (6/12 months): $60 ($25 aeronautics / $35 SAF)
event aircraft_kind(plane27, 2027) = single_engine_fixed_wing on 2027-07-10 attested by plane27
event aircraft_first_reg_month(plane27, 2027) = 7 on 2027-07-10 attested by plane27

# 2028 aircraft excise tax: 2% annual inflation adjustment unencoded
event aircraft_kind(plane28, 2028) = single_engine_fixed_wing on 2028-01-15 attested by plane28

# Luxury aircraft purchase ($1.2M selling price + $300k trade-in) -> 10% of ($1.2M - $500k) = $70,000
event lux_air_date(jet) = 2026-05-01 on 2026-05-01 attested by jet
event lux_air_selling_price(jet) = $1,200,000 on 2026-05-01 attested by jet
event lux_air_tradein_value(jet) = $300,000 on 2026-05-01 attested by jet
"#);
    assert_eq!(value(&mut m, "wa_aircraft_excise_tax", &[s("plane27"), int(2027)]), Holds::Value(usd("60")));
    assert_eq!(value(&mut m, "aircraft_aeronautics_deposit", &[s("plane27"), int(2027)]), Holds::Value(usd("25")));
    assert_eq!(value(&mut m, "aircraft_saf_deposit", &[s("plane27"), int(2027)]), Holds::Value(usd("35")));
    assert_eq!(value(&mut m, "wa_aircraft_excise_tax", &[s("plane28"), int(2028)]), Holds::Undecided);
    assert_eq!(value(&mut m, "wa_noncommercial_aircraft_tax", &[s("jet")]), Holds::Value(usd("70000")));
    assert_eq!(value(&mut m, "lux_air_saf_account_deposit", &[s("jet")]), Holds::Value(usd("70000")));
    checked_proof(&mut m, "wa_aircraft_excise_tax", &[s("plane27"), int(2027)]);
    checked_proof(&mut m, "wa_noncommercial_aircraft_tax", &[s("jet")]);
}

#[test]
fn wa_syrup_and_988_line_taxes() {
    let mut m = eval(r#"
ledger test "WA syrup tax (ch. 82.64) and 988 behavioral health line tax (ch. 82.86)"
use rules.wa.rcw82_64
use rules.wa.rcw82_86

# Syrup: 250.5 gallons wholesale with $50.50 other-state credit -> $200 net tax
event syrup_gallons(cola) = 250.5 on 2026-06-01 attested by cola
event syrup_other_state_tax_paid(cola) = $50.50 on 2026-06-01 attested by cola

# 988 line tax: 100 VoIP lines capped at 25 simultaneous outward channels @ $0.40 -> $10 ($1 mobile crisis)
event line988_date(pbx) = 2026-06-01 on 2026-06-01 attested by pbx
event line988_kind(pbx) = interconnected_voip on 2026-06-01 attested by pbx
event line988_count(pbx) = 100 on 2026-06-01 attested by pbx
event line988_simultaneous_outward_cap(pbx) = 25 on 2026-06-01 attested by pbx
"#);
    assert_eq!(value(&mut m, "syrup_other_state_credit", &[s("cola")]), Holds::Value(usd("50.50")));
    assert_eq!(value(&mut m, "wa_syrup_tax", &[s("cola")]), Holds::Value(usd("200")));
    assert_eq!(value(&mut m, "syrup_buyer_debt_to_wholesaler", &[s("cola")]), Holds::Value(usd("200")));
    assert_eq!(value(&mut m, "wa_988_line_tax", &[s("pbx")]), Holds::Value(usd("10")));
    assert_eq!(value(&mut m, "line988_mobile_crisis_dedication", &[s("pbx")]), Holds::Value(usd("1")));
    checked_proof(&mut m, "wa_syrup_tax", &[s("cola")]);
    checked_proof(&mut m, "wa_988_line_tax", &[s("pbx")]);
}

#[test]
fn wa_zev_credits_and_hazardous_substance_taxes() {
    let mut m = eval(r#"
ledger test "WA surplus ZEV credits tax (ch. 82.17) and hazardous substance tax (ch. 82.21)"
use rules.wa.rcw82_17
use rules.wa.rcw82_21

# ZEV credits: 30,000 vehicles, $10M sold (2% = $200k) + 5,000 banked @ $2,000 (10% = $1M) = $1.2M
event zev_activity_date(evco, 2025) = 2026-06-01 on 2026-06-01 attested by evco
event zev_vehicles_associated(evco, 2025) = 30,000 on 2026-06-01 attested by evco
event zev_sold_credits_price(evco, 2025) = $10,000,000 on 2026-06-01 attested by evco
event zev_banked_credits(evco, 2025) = 5,000 on 2026-06-01 attested by evco
event zev_avg_credit_price(evco, 2025) = $2,000 on 2026-06-01 attested by evco

# ZEV credits below 25,000 vehicle threshold -> $0
event zev_activity_date(smallco, 2025) = 2026-06-01 on 2026-06-01 attested by smallco
event zev_vehicles_associated(smallco, 2025) = 24,999 on 2026-06-01 attested by smallco
event zev_sold_credits_price(smallco, 2025) = $5,000,000 on 2026-06-01 attested by smallco

# HST volumetric petroleum (FY 2027 = $1.49/bbl): 10,000 bbl = $14,900 ($8,940 op / $3,725 cap / $2,235 storm)
event hst_possession_date(refinery) = 2026-10-15 on 2026-10-15 attested by refinery
event hst_substance_kind(refinery) = petroleum_barrel on 2026-10-15 attested by refinery
event hst_barrels(refinery) = 10,000 on 2026-10-15 attested by refinery

# HST FY 2028+ per-barrel rate unencoded -> undecided
event hst_possession_date(future_bbl) = 2027-07-01 on 2027-07-01 attested by future_bbl
event hst_substance_kind(future_bbl) = petroleum_barrel on 2027-07-01 attested by future_bbl
event hst_barrels(future_bbl) = 1,000 on 2027-07-01 attested by future_bbl
"#);
    assert_eq!(value(&mut m, "zev_sale_tax", &[s("evco"), int(2025)]), Holds::Value(usd("200000")));
    assert_eq!(value(&mut m, "zev_banking_tax", &[s("evco"), int(2025)]), Holds::Value(usd("1000000")));
    assert_eq!(value(&mut m, "wa_zev_credit_tax", &[s("evco"), int(2025)]), Holds::Value(usd("1200000")));
    assert_eq!(value(&mut m, "zev_ev_incentive_deposit", &[s("evco"), int(2025)]), Holds::Value(usd("360000")));
    assert_eq!(value(&mut m, "zev_general_fund_deposit", &[s("evco"), int(2025)]), Holds::Value(usd("840000")));
    assert_eq!(value(&mut m, "wa_zev_credit_tax", &[s("smallco"), int(2025)]), Holds::Value(usd("0")));
    assert_eq!(value(&mut m, "wa_hazardous_substance_tax", &[s("refinery")]), Holds::Value(usd("14900")));
    assert_eq!(value(&mut m, "hst_operating_account_deposit", &[s("refinery")]), Holds::Value(usd("8940")));
    assert_eq!(value(&mut m, "hst_capital_account_deposit", &[s("refinery")]), Holds::Value(usd("3725")));
    assert_eq!(value(&mut m, "hst_stormwater_account_deposit", &[s("refinery")]), Holds::Value(usd("2235")));
    assert_eq!(value(&mut m, "wa_hazardous_substance_tax", &[s("future_bbl")]), Holds::Undecided);
    checked_proof(&mut m, "wa_zev_credit_tax", &[s("evco"), int(2025)]);
    checked_proof(&mut m, "wa_hazardous_substance_tax", &[s("refinery")]);
}

#[test]
fn wa_petroleum_products_and_vapor_products_taxes() {
    let mut m = eval(r#"
ledger test "WA petroleum products tax (ch. 82.23A) and vapor products tax (ch. 82.25)"
use rules.wa.rcw82_23a
use rules.wa.rcw82_25

# PPT: $1M wholesale @ 0.30% = $3,000; suspended above $30M balance -> $0
event ppt_possession_date(rack) = 2026-06-15 on 2026-06-15 attested by rack
event ppt_wholesale_value(rack) = $1,000,000 on 2026-06-15 attested by rack

event ppt_possession_date(susp) = 2026-06-15 on 2026-06-15 attested by susp
event ppt_wholesale_value(susp) = $1,000,000 on 2026-06-15 attested by susp
event ppt_quarterly_balance(susp) = $31,000,000 on 2026-06-15 attested by susp

# Vapor: 100 accessible 30 mL bottles @ $0.09/mL = $270, 40 credited ($108) -> $162 net ($81 / $81 split)
event vapor_event_date(bottles) = 2026-06-01 on 2026-06-01 attested by bottles
event vapor_container_accessible(bottles) = yes on 2026-06-01 attested by bottles
event vapor_ml_per_container(bottles) = 30 on 2026-06-01 attested by bottles
event vapor_container_count(bottles) = 100 on 2026-06-01 attested by bottles
event vapor_credited_containers(bottles) = 40 on 2026-06-01 attested by bottles

# Vapor: closed 2.5 mL pods * 100 @ $0.27/mL = $67.50
event vapor_event_date(pods) = 2026-06-01 on 2026-06-01 attested by pods
event vapor_ml_per_container(pods) = 2.5 on 2026-06-01 attested by pods
event vapor_container_count(pods) = 100 on 2026-06-01 attested by pods
"#);
    assert_eq!(value(&mut m, "wa_petroleum_products_tax", &[s("rack")]), Holds::Value(usd("3000")));
    assert_eq!(value(&mut m, "ppt_trust_account_deposit", &[s("rack")]), Holds::Value(usd("3000")));
    assert_eq!(value(&mut m, "wa_petroleum_products_tax", &[s("susp")]), Holds::Value(usd("0")));
    assert_eq!(value(&mut m, "vapor_distributor_credit", &[s("bottles")]), Holds::Value(usd("108")));
    assert_eq!(value(&mut m, "wa_vapor_products_tax", &[s("bottles")]), Holds::Value(usd("162")));
    assert_eq!(value(&mut m, "vapor_andy_hill_deposit", &[s("bottles")]), Holds::Value(usd("81")));
    assert_eq!(value(&mut m, "vapor_public_health_deposit", &[s("bottles")]), Holds::Value(usd("81")));
    assert_eq!(value(&mut m, "wa_vapor_products_tax", &[s("pods")]), Holds::Value(usd("67.50")));
    checked_proof(&mut m, "wa_petroleum_products_tax", &[s("rack")]);
    checked_proof(&mut m, "wa_vapor_products_tax", &[s("bottles")]);
}

#[test]
fn wa_icf_id_and_renewable_energy_taxes() {
    let mut m = eval(r#"
ledger test "WA ICF/ID provider tax (ch. 82.65A) and renewable energy tax (ch. 82.96)"
use rules.wa.rcw82_65a
use rules.wa.rcw82_96

# ICF/ID: $400k business + $100k state appropriations = $500k * 6% = $30,000
event icf_period_date(care) = 2026-06-01 on 2026-06-30 attested by care
event icf_service_gross_income(care) = $400,000 on 2026-06-30 attested by care
event icf_state_appropriation_income(care) = $100,000 on 2026-06-30 attested by care

# Renewable 2028+: 50 MW solar + 100 MWh storage -> $64,000 state + $191,950 local = $255,950
event ren_resource_kind(solar28, 2028) = solar on 2028-06-01 attested by solar28
event ren_generation_mw(solar28, 2028) = 50 on 2028-06-01 attested by solar28
event ren_storage_mwh(solar28, 2028) = 100 on 2028-06-01 attested by solar28

# Renewable 2031+: 100 MW wind ($120k state + $360k local) + 5%-capped single excess levy ($18k) = $498,000
event ren_resource_kind(wind31, 2031) = wind on 2031-06-01 attested by wind31
event ren_generation_mw(wind31, 2031) = 100 on 2031-06-01 attested by wind31
event ren_special_excess_levy(wind31, 2031) = $8,000,000 on 2031-06-01 attested by wind31
event ren_special_base_property_levies(wind31, 2031) = $100,000,000 on 2031-06-01 attested by wind31
"#);
    assert_eq!(value(&mut m, "wa_icf_id_tax", &[s("care")]), Holds::Value(usd("30000")));
    assert_eq!(value(&mut m, "icf_max_return_period_months", &[s("care")]), Holds::Value(int(1)));
    assert_eq!(value(&mut m, "wa_renewable_energy_state_tax", &[s("solar28"), int(2028)]), Holds::Value(usd("64000")));
    assert_eq!(value(&mut m, "wa_renewable_energy_local_tax", &[s("solar28"), int(2028)]), Holds::Value(usd("191950")));
    assert_eq!(value(&mut m, "wa_renewable_energy_tax", &[s("solar28"), int(2028)]), Holds::Value(usd("255950")));
    assert_eq!(value(&mut m, "ren_local_investment_deposit", &[s("solar28"), int(2028)]), Holds::Value(usd("64000")));
    assert_eq!(value(&mut m, "wa_renewable_energy_special_local_tax", &[s("wind31"), int(2031)]), Holds::Value(usd("18000")));
    assert_eq!(value(&mut m, "wa_renewable_energy_tax", &[s("wind31"), int(2031)]), Holds::Value(usd("498000")));
    checked_proof(&mut m, "wa_icf_id_tax", &[s("care")]);
    checked_proof(&mut m, "wa_renewable_energy_tax", &[s("solar28"), int(2028)]);
    checked_proof(&mut m, "wa_renewable_energy_tax", &[s("wind31"), int(2031)]);
}

#[test]
fn wa_911_excise_and_aircraft_fuel_taxes() {
    let mut m = eval(r#"
ledger test "WA 911 excise tax (ch. 82.14B) and aircraft fuel tax (ch. 82.42)"
use rules.wa.rcw82_14b
use rules.wa.rcw82_42

# 911 VoIP PBX: 100 lines capped at 25 channels @ $0.25 state + $0.70 county (capped from $0.85) = $23.75
event e911_date(pbx) = 2026-06-01 on 2026-06-01 attested by pbx
event e911_kind(pbx) = interconnected_voip on 2026-06-01 attested by pbx
event e911_count(pbx) = 100 on 2026-06-01 attested by pbx
event e911_voip_outward_cap(pbx) = 25 on 2026-06-01 attested by pbx
event e911_county_ordinance_rate(pbx) = $0.85 on 2026-06-01 attested by pbx
event e911_dor_admin_fee_rate(pbx) = 2% on 2026-06-01 attested by pbx

# Aircraft fuel: Oct 2026 ($0.18/gal) vs Nov 2026 ($0.25/gal, 72% aeronautics / 28% SAF)
event avfuel_date(oct26) = 2026-10-31 on 2026-10-31 attested by oct26
event avfuel_gallons(oct26) = 10,000 on 2026-10-31 attested by oct26

event avfuel_date(nov26) = 2026-11-01 on 2026-11-01 attested by nov26
event avfuel_gallons(nov26) = 200,000 on 2026-11-01 attested by nov26
"#);
    assert_eq!(value(&mut m, "e911_county_rate", &[s("pbx")]), Holds::Value(usd("0.70")));
    assert_eq!(value(&mut m, "wa_911_state_tax", &[s("pbx")]), Holds::Value(usd("6.25")));
    assert_eq!(value(&mut m, "wa_911_county_tax", &[s("pbx")]), Holds::Value(usd("17.50")));
    assert_eq!(value(&mut m, "wa_911_excise_tax", &[s("pbx")]), Holds::Value(usd("23.75")));
    assert_eq!(value(&mut m, "e911_dor_admin_fee", &[s("pbx")]), Holds::Value(usd("0.35")));
    assert_eq!(value(&mut m, "e911_county_account_distribution", &[s("pbx")]), Holds::Value(usd("17.15")));
    assert_eq!(value(&mut m, "wa_aircraft_fuel_tax", &[s("oct26")]), Holds::Value(usd("1800")));
    assert_eq!(value(&mut m, "avfuel_aeronautics_deposit", &[s("oct26")]), Holds::Value(usd("1800")));
    assert_eq!(value(&mut m, "wa_aircraft_fuel_tax", &[s("nov26")]), Holds::Value(usd("50000")));
    assert_eq!(value(&mut m, "avfuel_aeronautics_deposit", &[s("nov26")]), Holds::Value(usd("36000")));
    assert_eq!(value(&mut m, "avfuel_saf_infrastructure_deposit", &[s("nov26")]), Holds::Value(usd("14000")));
    assert!(holds(&mut m, "avfuel_eft_required", &[s("nov26")]));
    assert_eq!(value(&mut m, "avfuel_required_bond", &[s("nov26")]), Holds::Value(usd("100000")));
    checked_proof(&mut m, "wa_911_excise_tax", &[s("pbx")]);
    checked_proof(&mut m, "wa_aircraft_fuel_tax", &[s("nov26")]);
}

#[test]
fn wa_cigarette_and_tobacco_products_taxes() {
    let mut m = eval(r#"
ledger test "WA cigarette tax (ch. 82.24) and tobacco products tax (ch. 82.26)"
use rules.wa.rcw82_24
use rules.wa.rcw82_26

# 1,000 packs (20,000 cigarettes) @ $0.15125 = $3,025 less $6 stamp comp = $3,019
event cig_count(lot) = 20,000 on 2026-06-01 attested by lot
event cig_stamps_affixed(lot) = 1,000 on 2026-06-01 attested by lot

# Moist snuff <= 1.2 oz: 100 cans @ $2.526 = $252.60; little cigars: 2,000 @ $0.15125 = $302.50
event tob_product_kind(snuff) = moist_snuff on 2026-06-01 attested by snuff
event tob_snuff_oz_per_unit(snuff) = 1.2 on 2026-06-01 attested by snuff
event tob_unit_count(snuff) = 100 on 2026-06-01 attested by snuff

event tob_product_kind(little) = little_cigar on 2026-06-01 attested by little
event tob_unit_count(little) = 2,000 on 2026-06-01 attested by little

# Premium cigars capped at $0.65/cigar: 100 cigars, $500 -> $65; MRTP g(1) nicotine pouches: $1,000 -> $475
event tob_product_kind(cigars) = cigar on 2026-06-01 attested by cigars
event tob_taxable_sales_price(cigars) = $500 on 2026-06-01 attested by cigars
event tob_unit_count(cigars) = 100 on 2026-06-01 attested by cigars

event tob_product_kind(mrtp) = other_tobacco_or_nicotine on 2026-06-01 attested by mrtp
event tob_taxable_sales_price(mrtp) = $1,000 on 2026-06-01 attested by mrtp
event tob_mrtp_order(mrtp) = sec_387k_g1 on 2026-06-01 attested by mrtp
"#);
    assert_eq!(value(&mut m, "cig_gross_tax", &[s("lot")]), Holds::Value(usd("3025")));
    assert_eq!(value(&mut m, "wa_cigarette_tax", &[s("lot")]), Holds::Value(usd("3019")));
    assert_eq!(value(&mut m, "wa_tobacco_products_tax", &[s("snuff")]), Holds::Value(usd("252.60")));
    assert_eq!(value(&mut m, "wa_tobacco_products_tax", &[s("little")]), Holds::Value(usd("302.50")));
    assert_eq!(value(&mut m, "wa_tobacco_products_tax", &[s("cigars")]), Holds::Value(usd("65")));
    assert_eq!(value(&mut m, "wa_tobacco_products_tax", &[s("mrtp")]), Holds::Value(usd("475")));
    checked_proof(&mut m, "wa_cigarette_tax", &[s("lot")]);
    checked_proof(&mut m, "wa_tobacco_products_tax", &[s("snuff")]);
    checked_proof(&mut m, "wa_tobacco_products_tax", &[s("little")]);
}

#[test]
fn wa_timber_excise_tax_and_property_tax_deferral() {
    let mut m = eval(r#"
ledger test "WA timber excise tax (ch. 84.33) and senior property tax deferral (ch. 84.38)"
use rules.wa.rcw84_33
use rules.wa.rcw84_38

# Small harvester post-harvest (25% undocumented deduction) + enhanced aquatic credit (16% of tax)
event timber_harvest_year(small) = 2026 on 2026-06-30 attested by small
event timber_land_kind(small) = private_land on 2026-06-30 attested by small
event timber_valuation_method(small) = small_harvester_post_harvest on 2026-06-30 attested by small
event timber_annual_board_feet(small) = 500,000 on 2026-06-30 attested by small
event timber_small_gross_receipts(small) = $80,000 on 2026-06-30 attested by small
event timber_aquatic_resources_qualified(small) on 2026-06-30 attested by small

# Senior (age 60) property tax deferral under 2027 90% county median threshold (2026 c. 163 s. 103)
event prop_ex_owns_residence(alice, 2027) on 2027-03-01 attested by alice
event prop_ex_months_occupied(alice, 2027) = 12 on 2027-03-01 attested by alice
event prop_ex_birth_date(alice) = 1967-08-15 on 2027-03-01 attested by alice
event not prop_ex_has_spouse(alice, 2027) on 2027-03-01 attested by alice
event prop_ex_federal_agi(alice, 2027) = $90,000 on 2027-03-01 attested by alice
event prop_ex_county_median_income(alice, 2027) = $120,000 on 2027-03-01 attested by alice
event prop_ex_current_assessed_value(alice, 2027) = $500,000 on 2027-03-01 attested by alice
event defer_existing_liens(alice, 2027) = $100,000 on 2027-03-01 attested by alice
event defer_real_property_taxes(alice, 2027) = $6,000 on 2027-03-01 attested by alice
event defer_special_assessments(alice, 2027) = $1,500 on 2027-03-01 attested by alice
"#);
    assert_eq!(value(&mut m, "timber_taxable_value", &[s("small")]), Holds::Value(usd("60000")));
    assert_eq!(value(&mut m, "timber_aquatic_credit", &[s("small")]), Holds::Value(usd("480")));
    assert_eq!(value(&mut m, "wa_timber_county_tax", &[s("small")]), Holds::Value(usd("2400")));
    assert_eq!(value(&mut m, "wa_timber_state_tax", &[s("small")]), Holds::Value(usd("120")));
    assert_eq!(value(&mut m, "wa_timber_excise_tax", &[s("small")]), Holds::Value(usd("2520")));
    assert_eq!(value(&mut m, "defer_income_threshold", &[s("alice"), int(2027)]), Holds::Value(usd("108000")));
    assert_eq!(value(&mut m, "wa_property_tax_deferral", &[s("alice"), int(2027)]), Holds::Value(usd("7500")));
    assert_eq!(value(&mut m, "defer_annual_lien_interest", &[s("alice"), int(2027)]), Holds::Value(usd("375")));
    checked_proof(&mut m, "wa_timber_excise_tax", &[s("small")]);
    checked_proof(&mut m, "wa_property_tax_deferral", &[s("alice"), int(2027)]);
}

#[test]
fn wa_scoped_proofs_for_bo_timber_and_veteran_widow() {
    let mut m = eval(r#"
ledger test "WA scoped proofs across B&O credits/surcharge, timber tribal credit, and veteran widow grant"
use rules.wa.rcw82_04
use rules.wa.rcw84_33
use rules.wa.rcw84_39

# Small business B&O credit (RCW 82.04.4451): $200k retailing in 2026 -> $942 before credit, $378 credit, $564 net
event bo_wa_resident_or_domiciled(shop, 2026) on 2026-12-31 attested by shop
event bo_gross(shop, 2026, retailing) = $200,000 on 2026-12-31 attested by shop

# Financial institution above $250M total ($200M service + $100M retailing = $300M), but non-financial <= $250M -> $0 surcharge
event bo_wa_resident_or_domiciled(bank_under, 2026) on 2026-12-31 attested by bank_under
event bo_financial_institution(bank_under, 2026) on 2026-12-31 attested by bank_under
event bo_consolidated_group_net_income(bank_under, 2026) = $2,000,000,000 on 2026-12-31 attested by bank_under
event bo_gross(bank_under, 2026, service_and_other) = $200,000,000 on 2026-12-31 attested by bank_under
event bo_gross(bank_under, 2026, retailing) = $100,000,000 on 2026-12-31 attested by bank_under

# Financial institution with $200M service + $300M retailing -> ($300M - $250M) * 0.5% = $250,000 surcharge
event bo_wa_resident_or_domiciled(bank_over, 2026) on 2026-12-31 attested by bank_over
event bo_financial_institution(bank_over, 2026) on 2026-12-31 attested by bank_over
event bo_consolidated_group_net_income(bank_over, 2026) = $2,000,000,000 on 2026-12-31 attested by bank_over
event bo_gross(bank_over, 2026, service_and_other) = $200,000,000 on 2026-12-31 attested by bank_over
event bo_gross(bank_over, 2026, retailing) = $300,000,000 on 2026-12-31 attested by bank_over

# Timber harvest with tribal agreement credit: $100k stumpage -> $5,000 gross, $800 aquatic, $2,000 tribal -> $2,200 net
event timber_harvest_year(tribal_h) = 2026 on 2026-06-30 attested by tribal_h
event timber_land_kind(tribal_h) = private_land on 2026-06-30 attested by tribal_h
event timber_valuation_method(tribal_h) = standard_stumpage on 2026-06-30 attested by tribal_h
event timber_stumpage_value(tribal_h) = $100,000 on 2026-06-30 attested by tribal_h
event timber_aquatic_resources_qualified(tribal_h) on 2026-06-30 attested by tribal_h
event timber_tribal_agreement_tax(tribal_h) = $2,000 on 2026-06-30 attested by tribal_h

# Veteran widow grant in 2026 (local regular $5 + school part 1 $2) and 2028 (local regular $6 only)
event prop_ex_owns_residence(helen, 2026) on 2026-03-01 attested by helen
event prop_ex_months_occupied(helen, 2026) = 12 on 2026-03-01 attested by helen
event prop_ex_birth_date(helen) = 1960-05-01 on 2026-03-01 attested by helen
event prop_ex_federal_agi(helen, 2026) = $55,000 on 2026-03-01 attested by helen
event prop_ex_county_median_income(helen, 2026) = $100,000 on 2026-03-01 attested by helen
event prop_ex_current_assessed_value(helen, 2026) = $250,000 on 2026-03-01 attested by helen
event prop_ex_local_regular_levy_per_1000(helen, 2026) = 5 on 2026-03-01 attested by helen
event prop_ex_state_school_part_one_levy_per_1000(helen, 2026) = 2 on 2026-03-01 attested by helen
event vet_widow_qualifying_cause(helen, 2026) = service_connected_death on 2026-03-01 attested by helen

event prop_ex_owns_residence(clara, 2028) on 2028-03-01 attested by clara
event prop_ex_months_occupied(clara, 2028) = 12 on 2028-03-01 attested by clara
event prop_ex_birth_date(clara) = 1964-08-15 on 2028-03-01 attested by clara
event not prop_ex_has_spouse(clara, 2028) on 2028-03-01 attested by clara
event prop_ex_federal_agi(clara, 2028) = $82,500 on 2028-03-01 attested by clara
event prop_ex_county_median_income(clara, 2028) = $100,000 on 2028-03-01 attested by clara
event prop_ex_current_assessed_value(clara, 2028) = $300,000 on 2028-03-01 attested by clara
event prop_ex_local_regular_levy_per_1000(clara, 2028) = 6 on 2028-03-01 attested by clara
event vet_widow_qualifying_cause(clara, 2028) = va_100_pct_10_years on 2028-03-01 attested by clara
"#);
    assert_eq!(value(&mut m, "bo_small_business_credit", &[s("shop"), int(2026)]), Holds::Value(usd("378")));
    let lines = checked_proof(&mut m, "bo_small_business_credit", &[s("shop"), int(2026)]);
    assert!(lines.iter().any(|l| l.contains("without bo_small_business_credit")), "{:#?}", lines);

    assert_eq!(value(&mut m, "bo_high_grossing_surcharge", &[s("bank_under"), int(2026)]), Holds::Value(usd("0")));
    let lines = checked_proof(&mut m, "bo_high_grossing_surcharge", &[s("bank_under"), int(2026)]);
    assert!(lines.iter().any(|l| l.contains("assuming bo_taxable_amount(bank_under, 2026, service_and_other) = $0.00")), "{:#?}", lines);

    assert_eq!(value(&mut m, "bo_high_grossing_surcharge", &[s("bank_over"), int(2026)]), Holds::Value(usd("250000")));
    let lines = checked_proof(&mut m, "bo_high_grossing_surcharge", &[s("bank_over"), int(2026)]);
    assert!(lines.iter().any(|l| l.contains("without \"rcw82_04/82.04.288(3)(a)-fin\"")), "{:#?}", lines);

    assert_eq!(value(&mut m, "timber_tribal_credit", &[s("tribal_h")]), Holds::Value(usd("2000")));
    assert_eq!(value(&mut m, "wa_timber_excise_tax", &[s("tribal_h")]), Holds::Value(usd("2200")));
    let lines = checked_proof(&mut m, "timber_tribal_credit", &[s("tribal_h")]);
    assert!(lines.iter().any(|l| l.contains("without timber_tribal_credit")), "{:#?}", lines);

    assert_eq!(value(&mut m, "vet_widow_full_year_grant", &[s("helen"), int(2026)]), Holds::Value(usd("560")));
    let lines = checked_proof(&mut m, "vet_widow_full_year_grant", &[s("helen"), int(2026)]);
    assert!(lines.iter().any(|l| l.contains("assuming wa_residence_taxable_regular_value(helen, 2026) = $80,000.00")), "{:#?}", lines);

    assert_eq!(value(&mut m, "vet_widow_full_year_grant", &[s("clara"), int(2028)]), Holds::Value(usd("600")));
    let lines = checked_proof(&mut m, "vet_widow_full_year_grant", &[s("clara"), int(2028)]);
    assert!(lines.iter().any(|l| l.contains("assuming wa_residence_taxable_regular_value(clara, 2028) = $100,000.00")), "{:#?}", lines);
}

#[test]
fn wa_fuel_tax_border_fuel_and_mvet() {
    let mut m = eval(r#"
ledger test "WA fuel tax (ch. 82.38), border area fuel tax (ch. 82.47), and MVET (ch. 82.44)"
use rules.wa.rcw82_38
use rules.wa.rcw82_44
use rules.wa.rcw82_47

# Fuel tax: FY 2028 (Oct 2028) special fuel with recursive 2% indexing under (12) and (13): $0.649/gal
event fuel_date(diesel) = 2028-10-01 on 2028-10-01 attested by diesel
event fuel_kind(diesel) = special_fuel on 2028-10-01 attested by diesel
event fuel_gallons(diesel) = 10,000 on 2028-10-01 attested by diesel
event fuel_previously_taxed_gallons(diesel) = 2,000 on 2028-10-01 attested by diesel

# CNG vehicle annual license fee in lieu of special fuel tax (RCW 82.38.075)
event fuel_ng_reg_year(cng) = 2027 on 2027-01-15 attested by cng
event fuel_ng_gvw(cng) = 15,000 on 2027-01-15 attested by cng

# Border area fuel tax (Blaine, 15% PCE IPD growth -> $0.023 cap)
event border_fuel_jurisdiction_kind(blaine) = city_or_town on 2026-06-01 attested by blaine
event border_fuel_miles_to_crossing(blaine) = 1 on 2026-06-01 attested by blaine
event border_fuel_ballot_year(blaine) = 2026 on 2026-06-01 attested by blaine
event border_fuel_pce_ipd_change(blaine) = 15% on 2026-06-01 attested by blaine
event border_fuel_approved_rate(blaine) = $0.025 on 2026-06-01 attested by blaine
event border_fuel_gallons(blaine) = 50,000 on 2026-06-01 attested by blaine

# MVET: $40k car, year 3 (72%), $4,480 disability mods, 1.1% local rate -> $220
event mvet_vehicle_kind(sedan) = passenger_or_other on 2026-05-01 attested by sedan
event mvet_base_msrp(sedan) = $40,000 on 2026-05-01 attested by sedan
event mvet_year_of_service(sedan) = 3 on 2026-05-01 attested by sedan
event mvet_disability_mod_value(sedan) = $4,480 on 2026-05-01 attested by sedan
event mvet_local_rate(sedan) = 1.1% on 2026-05-01 attested by sedan
"#);
    assert_eq!(value(&mut m, "fuel_rate_per_gallon", &[s("special_fuel"), bracton::values::Value::Date(date(2028, 10, 1))]), Holds::Value(usd("0.649")));
    assert_eq!(value(&mut m, "wa_fuel_tax", &[s("diesel")]), Holds::Value(usd("5192")));
    assert_eq!(value(&mut m, "wa_natural_gas_propane_license_fee", &[s("cng")]), Holds::Value(usd("401.65")));
    assert_eq!(value(&mut m, "wa_border_area_fuel_tax", &[s("blaine")]), Holds::Value(usd("1150")));
    assert_eq!(value(&mut m, "wa_motor_vehicle_excise_tax", &[s("sedan")]), Holds::Value(usd("220")));
    checked_proof(&mut m, "wa_fuel_tax", &[s("diesel")]);
    checked_proof(&mut m, "wa_natural_gas_propane_license_fee", &[s("cng")]);
    checked_proof(&mut m, "wa_border_area_fuel_tax", &[s("blaine")]);
    checked_proof(&mut m, "wa_motor_vehicle_excise_tax", &[s("sedan")]);
}

#[test]
fn wa_main_street_estate_apportionment_historic_and_limited_income_deferral() {
    let mut m = eval(r#"
ledger test "WA Main Street (ch. 82.73), estate apportionment (ch. 83.110A), historic (ch. 84.26), and limited-income deferral (ch. 84.37)"
use rules.wa.rcw82_73
use rules.wa.rcw83_110a
use rules.wa.rcw84_26
use rules.wa.rcw84_37

# Main Street credit: 75% of $100k = $75k
event ms_recipient(cafe, 2026) = program on 2026-02-01 attested by cafe
event ms_contribution_year(cafe, 2026) = 2025 on 2026-02-01 attested by cafe
event ms_approved_contribution(cafe, 2026) = $100,000 on 2026-02-01 attested by cafe
event ms_actual_contribution(cafe, 2026) = $100,000 on 2026-02-01 attested by cafe
event ms_city_population_at_designation(cafe, 2026) = 45,000 on 2026-02-01 attested by cafe
event ms_bo_and_put_tax_due(cafe, 2026) = $90,000 on 2026-02-01 attested by cafe

# Estate tax apportionment: IRC 2044 QTIP incremental split
event ea_death_date(est) = 2026-07-15 on 2026-08-01 attested by est
event ea_total_estate_tax(est) = $500,000 on 2026-08-01 attested by est
event ea_tax_without_2044(est) = $200,000 on 2026-08-01 attested by est
event ea_interest_kind(est, qtip) = qtip_2044 on 2026-08-01 attested by est
event ea_interest_fmv(est, qtip) = $2,000,000 on 2026-08-01 attested by est
event ea_interest_kind(est, heir) = general on 2026-08-01 attested by est
event ea_interest_fmv(est, heir) = $2,000,000 on 2026-08-01 attested by est

# Historic property special valuation + disqualification recapture
event hist_register_kind(hotel) = national_register on 2025-09-01 attested by hotel
event hist_application_year(hotel) = 2025 on 2025-09-01 attested by hotel
event hist_pre_rehab_improvement_value(hotel) = $800,000 on 2025-09-01 attested by hotel
event hist_rehab_cost(hotel) = $300,000 on 2025-09-01 attested by hotel
event hist_assessed_value(hotel, 2026) = $1,200,000 on 2026-01-15 attested by hotel
event hist_levy_rate_per_1000(hotel, 2026) = 10 on 2026-01-15 attested by hotel

# Limited-income property tax deferral (ch. 84.37)
event prop_ex_owns_residence(maya, 2026) on 2026-06-01 attested by maya
event prop_ex_months_occupied(maya, 2026) = 12 on 2026-06-01 attested by maya
event prop_ex_federal_agi(maya, 2026) = $48,000 on 2026-06-01 attested by maya
event prop_ex_current_assessed_value(maya, 2026) = $400,000 on 2026-06-01 attested by maya
event defer_existing_liens(maya, 2026) = $100,000 on 2026-06-01 attested by maya
event li_defer_ownership_years(maya, 2026) = 8 on 2026-06-01 attested by maya
event li_defer_annual_statement_total(maya, 2026) = $5,000 on 2026-06-01 attested by maya
event li_defer_first_half_paid(maya, 2026) = $2,500 on 2026-06-01 attested by maya
event li_defer_fed_short_oct_prev2(maya, 2026) = 4.2% on 2026-06-01 attested by maya
event li_defer_fed_short_jan_prev1(maya, 2026) = 4.4% on 2026-06-01 attested by maya
event li_defer_fed_short_apr_prev1(maya, 2026) = 4.6% on 2026-06-01 attested by maya
event li_defer_fed_short_jul_prev1(maya, 2026) = 4.4% on 2026-06-01 attested by maya
"#);
    assert_eq!(value(&mut m, "wa_main_street_credit", &[s("cafe"), int(2026)]), Holds::Value(usd("75000")));
    assert_eq!(value(&mut m, "wa_estate_tax_apportioned", &[s("est"), s("qtip")]), Holds::Value(usd("300000")));
    assert_eq!(value(&mut m, "wa_estate_tax_apportioned", &[s("est"), s("heir")]), Holds::Value(usd("200000")));
    assert_eq!(value(&mut m, "wa_historic_special_valuation", &[s("hotel"), int(2026)]), Holds::Value(usd("900000")));
    assert_eq!(value(&mut m, "wa_historic_annual_tax_savings", &[s("hotel"), int(2026)]), Holds::Value(usd("3000")));
    assert_eq!(value(&mut m, "wa_limited_income_property_tax_deferral", &[s("maya"), int(2026)]), Holds::Value(usd("2500")));
    assert_eq!(value(&mut m, "li_defer_first_year_interest", &[s("maya"), int(2026)]), Holds::Value(usd("150")));
    checked_proof(&mut m, "wa_main_street_credit", &[s("cafe"), int(2026)]);
    checked_proof(&mut m, "wa_estate_tax_apportioned", &[s("est"), s("qtip")]);
    checked_proof(&mut m, "wa_historic_special_valuation", &[s("hotel"), int(2026)]);
    checked_proof(&mut m, "wa_limited_income_property_tax_deferral", &[s("maya"), int(2026)]);
    checked_proof(&mut m, "li_defer_first_year_interest", &[s("maya"), int(2026)]);
}
