//! Tests for King County Code tax rules (Titles 4 and 4A KCC) and the King County site presets.

mod common;

use bracton::engine::{Model, Suppose};
use bracton::form;
use bracton::lang;
use common::*;
use indexmap::IndexMap;
use serde_json::{json, Value as Json};
use std::rc::Rc;

fn eval(ledger: &str) -> Model {
    let path = root().join("king_tax_test.brac");
    let open = IndexMap::from([(path.clone(), ledger.to_string())]);
    let program = Rc::new(lang::load(&path, Some(&open)).unwrap_or_else(|e| panic!("{}", e)));
    Model::new(program, None, Suppose::new())
}

fn holds(m: &mut Model, pred: &str, args: &[bracton::values::Value]) -> bool {
    m.cell(pred, args).map(|c| !c.holding.is_empty()).unwrap_or(false)
}

#[test]
fn kc_timber_excise_tax_private_public_and_deminimis() {
    let mut m = eval(r#"
ledger test "King County timber excise tax (K.C.C. ch. 4.35)"
use rules.king.kcc4_35

# Private land: $100,000 * 4% = $4,000
event kc_timber_land_kind(priv) = :private_land on 2026-06-30 attested by priv
event kc_timber_stumpage_value(priv) = $100,000 on 2026-06-30 attested by priv

# Public land in 2010: $100,000 * 2.7% = $2,700
event kc_timber_land_kind(pub10) = :public_land on 2010-06-30 attested by pub10
event kc_timber_harvest_year(pub10) = 2010 on 2010-06-30 attested by pub10
event kc_timber_stumpage_value(pub10) = $100,000 on 2010-06-30 attested by pub10

# Public land in 2026: $100,000 * 4.0% = $4,000
event kc_timber_land_kind(pub26) = :public_land on 2026-06-30 attested by pub26
event kc_timber_harvest_year(pub26) = 2026 on 2026-06-30 attested by pub26
event kc_timber_stumpage_value(pub26) = $100,000 on 2026-06-30 attested by pub26

# Small harvest under $50 liability ($1,000 * 4% = $40 < $50) -> excused ($0)
event kc_timber_land_kind(small) = :private_land on 2026-06-30 attested by small
event kc_timber_stumpage_value(small) = $1,000 on 2026-06-30 attested by small
"#);
    assert_eq!(value(&mut m, "kc_timber_excise_tax", &[s("priv")]), Holds::Value(usd("4000")));
    assert_eq!(value(&mut m, "kc_timber_excise_tax", &[s("pub10")]), Holds::Value(usd("2700")));
    assert_eq!(value(&mut m, "kc_timber_excise_tax", &[s("pub26")]), Holds::Value(usd("4000")));
    assert_eq!(value(&mut m, "kc_timber_gross_tax", &[s("small")]), Holds::Value(usd("40")));
    assert_eq!(value(&mut m, "kc_timber_excise_tax", &[s("small")]), Holds::Value(usd("0")));
}

#[test]
fn kc_sales_use_tax_city_credit_lodging_cap_and_car_rental() {
    let mut m = eval(r#"
ledger test "King County sales and use taxes (K.C.C. ch. 4A.500)"
use rules.king.kcc4a_500

# Unincorporated general sale in 2026: 1.0% + 0.1% + 0.2% + 0.1% + 0.1% + 0.1% = 1.6% -> $16.00; stadium credit tax = $0.16
event kc_sale_date(uninc) = 2026-06-15 on 2026-06-15 attested by uninc
event kc_sale_price(uninc) = $1,000 on 2026-06-15 attested by uninc

# City sale with 0.85% city credit: net local option 0.15% + 0.6% dedicated = 0.75% -> $7.50
event kc_sale_date(city) = 2026-06-15 on 2026-06-15 attested by city
event kc_sale_price(city) = $1,000 on 2026-06-15 attested by city
event kc_city_sales_tax_rate(city) = 0.85% on 2026-06-15 attested by city

# Retail car rental (5 days): 1.6% + 1.0% = 2.6% -> $13.00 on $500
event kc_sale_date(car) = 2026-06-15 on 2026-06-15 attested by car
event kc_sale_price(car) = $500 on 2026-06-15 attested by car
event kc_is_retail_car_rental(car) on 2026-06-15 attested by car
event kc_car_rental_days(car) = 5 on 2026-06-15 attested by car

# Repair shop loaner: excluded from 1% car rental tax -> 1.6% -> $8.00 on $500
event kc_sale_date(loaner) = 2026-06-15 on 2026-06-15 attested by loaner
event kc_sale_price(loaner) = $500 on 2026-06-15 attested by loaner
event kc_is_retail_car_rental(loaner) on 2026-06-15 attested by loaner
event kc_car_rental_days(loaner) = 5 on 2026-06-15 attested by loaner
event kc_car_rental_repair_loaner(loaner) on 2026-06-15 attested by loaner

# Lodging at 11.9% prior rate (cap 12%): only 0.1% headroom -> Metro 2000 gets 0.1%, Metro 2006/CJ26/BH get 0%
# Total county ch. 4A.500 = 1.0% local + 0.1% CJ94 + 0.1% Metro 2000 = 1.2% -> $12.00 on $1,000
event kc_sale_date(hotel) = 2026-06-15 on 2026-06-15 attested by hotel
event kc_sale_price(hotel) = $1,000 on 2026-06-15 attested by hotel
event kc_sale_is_lodging(hotel) on 2026-06-15 attested by hotel
event kc_lodging_other_tax_rate(hotel) = 11.9% on 2026-06-15 attested by hotel

# Sale on 2035-01-01: behavioral health 0.1% expired -> 1.5% -> $15.00 on $1,000
event kc_sale_date(after35) = 2035-01-01 on 2035-01-01 attested by after35
event kc_sale_price(after35) = $1,000 on 2035-01-01 attested by after35
"#);
    assert_eq!(value(&mut m, "kc_sales_use_tax", &[s("uninc")]), Holds::Value(usd("16")));
    assert_eq!(value(&mut m, "kc_stadium_sales_tax", &[s("uninc")]), Holds::Value(usd("0.16")));
    assert_eq!(value(&mut m, "kc_sales_use_tax", &[s("city")]), Holds::Value(usd("7.50")));
    assert_eq!(value(&mut m, "kc_sales_use_tax", &[s("car")]), Holds::Value(usd("13")));
    assert_eq!(value(&mut m, "kc_sales_use_tax", &[s("loaner")]), Holds::Value(usd("8")));
    assert_eq!(value(&mut m, "kc_sales_use_tax", &[s("hotel")]), Holds::Value(usd("12")));
    assert_eq!(value(&mut m, "kc_sales_use_tax", &[s("after35")]), Holds::Value(usd("15")));
}

#[test]
fn kc_affordable_housing_and_housing_services_taxes() {
    let mut m = eval(r#"
ledger test "King County housing sales and use taxes (K.C.C. ch. 4A.501 & 4A.503)"
use rules.king.kcc4a_501
use rules.king.kcc4a_503

# Unincorporated 0.0146% on $100,000 -> $14.60
event kc_ah_sale_date(u) = 2026-06-15 on 2026-06-15 attested by u
event kc_ah_sale_price(u) = $100,000 on 2026-06-15 attested by u
event kc_ah_city_status(u) = :unincorporated on 2026-06-15 attested by u

# Participating city without qualifying local tax: 0.0073% -> $7.30
event kc_ah_sale_date(p_no) = 2026-06-15 on 2026-06-15 attested by p_no
event kc_ah_sale_price(p_no) = $100,000 on 2026-06-15 attested by p_no
event kc_ah_city_status(p_no) = :participating_city_no_local_tax on 2026-06-15 attested by p_no

# Participating city WITH qualifying local tax -> $0
event kc_ah_sale_date(p_yes) = 2026-06-15 on 2026-06-15 attested by p_yes
event kc_ah_sale_price(p_yes) = $100,000 on 2026-06-15 attested by p_yes
event kc_ah_city_status(p_yes) = :participating_city_with_local_tax on 2026-06-15 attested by p_yes

# Income eligibility check: $60,000 vs $100,000 median -> eligible
event kc_ah_beneficiary_income(u) = $60,000 on 2026-06-15 attested by u
event kc_ah_county_median_income(u) = $100,000 on 2026-06-15 attested by u

# Chapter 4A.503 Health Through Housing: 0.1% on $100,000 = $100; large city 30% = $30; bond cap 50% = $50
event kc_hth_sale_price(hth) = $100,000 on 2026-06-15 attested by hth
event kc_hth_city_population(hth) = 750000 on 2026-06-15 attested by hth
"#);
    assert_eq!(value(&mut m, "kc_affordable_housing_sales_tax", &[s("u")]), Holds::Value(usd("14.60")));
    assert_eq!(value(&mut m, "kc_affordable_housing_distributable", &[s("u")]), Holds::Value(usd("14.60")));
    assert_eq!(value(&mut m, "kc_affordable_housing_sales_tax", &[s("p_no")]), Holds::Value(usd("7.30")));
    assert_eq!(value(&mut m, "kc_affordable_housing_sales_tax", &[s("p_yes")]), Holds::Value(usd("0")));
    assert!(holds(&mut m, "kc_affordable_housing_income_eligible", &[s("u")]));

    assert_eq!(value(&mut m, "kc_housing_services_sales_tax", &[s("hth")]), Holds::Value(usd("100")));
    assert_eq!(value(&mut m, "kc_hth_large_city_min_spend", &[s("hth")]), Holds::Value(usd("30")));
    assert_eq!(value(&mut m, "kc_hth_max_bond_repayment", &[s("hth")]), Holds::Value(usd("50")));
}

#[test]
fn kc_special_excise_taxes_stadium_reet_and_e911() {
    let mut m = eval(r#"
ledger test "King County special excise taxes (K.C.C. ch. 4A.510)"
use rules.king.kcc4a_510

# Baseball stadium admissions: $10.05 -> 51 increments of $0.20 -> $0.51
event kc_baseball_admission_charge(bb) = $10.05 on 2026-06-15 attested by bb

# Stadium & exhibition center admissions: $200 * 3.1% = $6.20; after bonds retired: 10% = $20.00
event kc_stadium_admission_charge(st1) = $200 on 2026-06-15 attested by st1
event kc_stadium_admission_charge(st2) = $200 on 2026-06-15 attested by st2
event kc_stadium_bonds_retired(st2) on 2026-06-15 attested by st2

# Charitable 501(c)(3) fundraising event -> exempt ($0)
event kc_stadium_admission_charge(charity) = $200 on 2026-06-15 attested by charity
event kc_stadium_501c3_sponsor(charity) on 2026-06-15 attested by charity
event kc_stadium_501c3_receives_benefit(charity) on 2026-06-15 attested by charity
event kc_stadium_501c3_charitable_fundraising(charity) on 2026-06-15 attested by charity

# Stadium parking: $50 * 1% = $0.50; post-retirement: $50 * 10% = $5.00
event kc_stadium_parking_charge(pk1) = $50 on 2026-06-15 attested by pk1
event kc_stadium_parking_charge(pk2) = $50 on 2026-06-15 attested by pk2
event kc_stadium_bonds_retired(pk2) on 2026-06-15 attested by pk2

# Unincorporated REET: $800,000 * (0.25% + 0.25%) = $4,000; 1% admin fee on REET 1 ($2,000) = $20
event kc_reet_unincorporated(home) on 2026-06-15 attested by home
event kc_reet_selling_price(home) = $800,000 on 2026-06-15 attested by home

# City REET collection admin fee: 1% of $3,000 city REET = $30
event not kc_reet_unincorporated(city_home) on 2026-06-15 attested by city_home
event kc_reet_city_tax_collected(city_home) = $3,000 on 2026-06-15 attested by city_home

# Enhanced 911: 25 VoIP lines * $0.70 = $17.50
event kc_e911_kind(voip) = :interconnected_voip on 2026-06-15 attested by voip
event kc_e911_count(voip) = 25 on 2026-06-15 attested by voip
"#);
    assert_eq!(value(&mut m, "kc_baseball_admissions_tax", &[s("bb")]), Holds::Value(usd("0.51")));
    assert_eq!(value(&mut m, "kc_stadium_admissions_tax", &[s("st1")]), Holds::Value(usd("6.20")));
    assert_eq!(value(&mut m, "kc_stadium_admissions_tax", &[s("st2")]), Holds::Value(usd("20")));
    assert_eq!(value(&mut m, "kc_stadium_admissions_tax", &[s("charity")]), Holds::Value(usd("0")));
    assert_eq!(value(&mut m, "kc_stadium_parking_tax", &[s("pk1")]), Holds::Value(usd("0.50")));
    assert_eq!(value(&mut m, "kc_stadium_parking_tax", &[s("pk2")]), Holds::Value(usd("5")));
    assert_eq!(value(&mut m, "kc_real_estate_excise_tax", &[s("home")]), Holds::Value(usd("4000")));
    assert_eq!(value(&mut m, "kc_reet_admin_fee", &[s("home")]), Holds::Value(usd("20")));
    assert_eq!(value(&mut m, "kc_reet_admin_fee", &[s("city_home")]), Holds::Value(usd("30")));
    assert_eq!(value(&mut m, "kc_e911_excise_tax", &[s("voip")]), Holds::Value(usd("17.50")));
}

#[test]
fn king_site_presets_all_evaluate_to_expected_tax() {
    let code: Json = serde_json::from_str(&std::fs::read_to_string(root().join("site/county/king/code.json")).unwrap()).unwrap();
    let presets: Json = serde_json::from_str(&std::fs::read_to_string(root().join("site/county/king/presets.json")).unwrap()).unwrap();
    let entry = code["entry"].clone();
    let rules_dirs = code["rulesDirs"].clone();
    for p in presets.as_array().unwrap() {
        let name = p["name"].as_str().unwrap();
        let goal = &p["goal"];
        let year: i64 = goal["args"].as_array().unwrap().iter()
            .find_map(|a| a.as_str().and_then(|s| s.parse::<i64>().ok()))
            .unwrap_or(2026);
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
        let norm_amt = |s: &str| s.trim_end_matches(".00").to_string();
        assert_eq!(norm_amt(actual), norm_amt(expected), "preset {} mismatch: full reply {}", name, res);
    }
}
