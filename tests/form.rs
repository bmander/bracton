//! The interview on the site: answered as a person would, it ends with the tax and its proof.
//!
//! The site's form runs in the browser; here it runs on the same rules, natively, through
//! bracton::form::ask with the repository as its root.

mod common;

use bracton::form;
use common::*;
use serde_json::{json, Value as Json};
use std::collections::{BTreeSet, HashMap};

fn ask(request: &Json) -> Json {
    let reply = form::ask(&root(), &request.to_string()).unwrap_or_else(|e| panic!("{}", e));
    serde_json::from_str(&reply).unwrap()
}

/// An answer to a question by its key: the args and the value to give, each null where the
/// question's own args are taken, or to say yes. None answers no.
type Answer = Option<(Json, Json)>;

const YES: Answer = Some((Json::Null, Json::Null));

fn give(args: Json, value: &str) -> Answer {
    Some((args, json!(value)))
}

/// The answers by the key of the question they answer, in order: a question asked for each item
/// (each item of income) is given one each time it is asked, until there are no more.
fn answers(pairs: Vec<(&str, Answer)>) -> HashMap<String, Vec<Answer>> {
    let mut out: HashMap<String, Vec<Answer>> = HashMap::new();
    for (k, a) in pairs {
        out.entry(k.to_string()).or_default().push(a);
    }
    out
}

/// A single filer whose taxable income comes to $50,000: $62,000 of wages, less the standard deduction.
fn single() -> Vec<(&'static str, Answer)> {
    vec![("individual(you)", YES),
         ("income_item(you, 2018, ?, ?)", give(json!(["you", "2018", "compensation", "wages"]), "62,000"))]
}

/// SINGLE, with these answers too, or instead.
fn single_and(more: Vec<(&'static str, Answer)>) -> HashMap<String, Vec<Answer>> {
    let mut all = single();
    all.extend(more);
    answers(all)
}

fn values_of(q: &Json) -> Json {
    Json::Array(q["args"].as_array().unwrap().iter().map(|a| a["value"].clone()).collect())
}

/// Ask until nothing is left: `answers` gives (args, value) for a question by its key, or
/// (null, null) to say yes; any other question is answered no, and "are there more?" no more.
/// `first`: answers given before any question is asked.
fn interview(year: i64, answers: &HashMap<String, Vec<Answer>>, first: Vec<Json>) -> (Json, Json) {
    interview_toward(year, Json::Null, answers, first)
}

/// The same, toward a goal other than the tax, where `goal` is not null.
fn interview_toward(year: i64, goal: Json, answers: &HashMap<String, Vec<Answer>>, first: Vec<Json>) -> (Json, Json) {
    let mut told = json!({"year": year, "goal": goal, "facts": first, "denied": []});
    let mut given: HashMap<String, usize> = HashMap::new();
    for _ in 0..30 {
        let r = ask(&told);
        if r["questions"].as_array().unwrap().is_empty() {
            return (r, told);
        }
        for q in r["questions"].as_array().unwrap() {
            let key = q["key"].as_str().unwrap().to_string();
            let n = given.get(&key).copied().unwrap_or(0);
            match answers.get(&key).and_then(|all| all.get(n)) {
                Some(Some((args, value))) => {
                    let args = if args.is_null() { values_of(q) } else { args.clone() };
                    told["facts"].as_array_mut().unwrap().push(json!({"pred": q["pred"], "args": args, "value": value}));
                    given.insert(key, n + 1);
                }
                _ => told["denied"].as_array_mut().unwrap().push(json!({"pred": q["pred"], "pattern": values_of(q)})),
            }
        }
    }
    panic!("the interview did not end")
}

fn labels(r: &Json) -> Vec<String> {
    r["proof"].as_array().unwrap().iter().filter_map(|s| s.get("label").and_then(|l| l.as_str()).map(String::from)).collect()
}

fn keys(r: &Json) -> Vec<String> {
    r["questions"].as_array().unwrap().iter().map(|q| q["key"].as_str().unwrap().to_string()).collect()
}

/// The line of a file in the repository, counted from 1.
fn line_of(path: &Json, line: &Json) -> String {
    let text = std::fs::read_to_string(root().join(path.as_str().unwrap())).unwrap();
    text.lines().nth(line.as_u64().unwrap() as usize - 1).unwrap().to_string()
}

fn decided_amount(r: &Json) -> (Json, Json) {
    (r["decided"].clone(), r["amount"].clone())
}

#[test]
fn the_first_questions() {
    deep(|| {
        let r = ask(&json!({"year": 2018, "facts": [], "denied": []}));
        let keys = keys(&r);
        assert_eq!(keys[..5], ["individual(you)", "corporation(you)", "estate(you)", "trust_arrangement(you)",
                               "income_item(you, 2018, ?, ?)"]);
        assert_eq!(keys.last().unwrap(), "parent_alive_at_close(you, 2018)");
        assert!(!keys.contains(&"taxable_income(you, 2018)".to_string())); // section 63 works it out
        assert!(!keys.contains(&"adjusted_gross_income(you, 2018)".to_string())); // and section 62
        assert!(!keys.contains(&"gross_income(you, 2018)".to_string())); // and section 61
        let income = &r["questions"][4];
        assert_eq!((&income["value"]["name"], &income["value"]["kind"]), (&json!("Amount"), &json!("unit")));
        // where it is declared, and the rule that asks for it, each a place in a file
        assert!(line_of(&income["declared"]["path"], &income["declared"]["line"]).starts_with("fact income_item("));
        let asker = &income["needed_by"];
        let label = asker["label"].as_str().unwrap().split_once('/').unwrap().1;
        assert!(line_of(&asker["path"], &asker["line"]).starts_with(&format!("rule {} ", label)));
    })
}

#[test]
fn the_age_is_asked_as_a_day_of_birth() {
    deep(|| {
        let told = json!({"year": 2018, "facts": [
            {"pred": "individual", "args": ["you"], "value": null},
            {"pred": "income_item", "args": ["you", "2018", "compensation", "wages"], "value": "62,000"},
            {"pred": "parent_alive_at_close", "args": ["you", "2018"], "value": null}],
            "denied": []});
        let r = ask(&told);
        assert!(keys(&r).contains(&"born(you)".to_string()));
        // one of 40, whose parent is living, is no child under section 1(g)
        let (r, _) = interview(2018, &single_and(vec![("parent_alive_at_close(you, 2018)", YES),
                                                      ("born(you)", give(Json::Null, "1978-04-02"))]), vec![]);
        assert_eq!(decided_amount(&r), (json!(true), json!("$6,939.50")));
    })
}

#[test]
fn a_single_filer() {
    deep(|| {
        let (r, _told) = interview(2018, &answers(single()), vec![]);
        assert_eq!(decided_amount(&r), (json!(true), json!("$6,939.50")));
        // $62,000 less the standard deduction of $12,000, worked out by section 63
        assert!(labels(&r).contains(&"sec63/63(b)".to_string()));
        // section 199A works out its deduction, nothing without a business; nothing is assumed
        assert!(labels(&r).contains(&"sec199A/nothing".to_string()));
        assert_eq!(r["assumed"], json!([]));
        // the $62,000 is wages, which section 61 makes gross income
        assert!(labels(&r).contains(&"sec61/61(a)(1)".to_string()));
        let texts: Vec<&str> = r["proof"].as_array().unwrap().iter().map(|s| s["text"].as_str().unwrap()).collect();
        assert!(texts.join(" ").replace('-', "_").contains("no_net_capital_gain"));
    })
}

#[test]
fn a_deduction_in_arriving_at_adjusted_gross_income() {
    deep(|| {
        // section 62 asks for the deductions it lists; $5,500 to an IRA comes off the $62,000
        let (r, told) = interview(2018, &single_and(vec![("deduction_219(you, 2018)", give(Json::Null, "5,500"))]), vec![]);
        assert_eq!(decided_amount(&r), (json!(true), json!("$5,729.50")));
        assert!(labels(&r).contains(&"sec62/62(a)(7)".to_string()));
        let asked: BTreeSet<&str> = told["denied"].as_array().unwrap().iter().map(|d| d["pred"].as_str().unwrap()).collect();
        for pred in ["trade_or_business_deductions", "deduction_223", "claim_under", "armed_forces_pcs_217"] {
            assert!(asked.contains(pred), "{:?}", asked);
        }
        // in 2018, section 217(k) suspends non-military moves, so civilian moves are not asked
        assert!(!asked.contains("work_move_217"), "{:?}", asked);
    })
}

#[test]
fn moving_expenses_for_armed_forces_pcs() {
    deep(|| {
        // $62,000 wages, active-duty PCS move: $3,500 household goods + $500 travel less $2,000
        // reimbursement = $2,000 off AGI ($48,000 taxable -> $6,499.50 tax, $440 less than $6,939.50)
        let (r, told) = interview(2018, &single_and(vec![
            ("armed_forces_pcs_217(you, ?, 2018)", Some((json!(["you", "fort_bragg", "2018"]), Json::Null))),
            ("moving_expense_217(you, fort_bragg, 2018, household_goods)", give(Json::Null, "3,500")),
            ("moving_expense_217(you, fort_bragg, 2018, travel_and_lodging)", give(Json::Null, "500")),
            ("moving_reimbursement_excluded_217(you, fort_bragg, 2018)", give(Json::Null, "2,000"))]), vec![]);
        assert_eq!(decided_amount(&r), (json!(true), json!("$6,499.50")));
        assert!(labels(&r).contains(&"sec217/217(g)(1)".to_string()));
        assert!(labels(&r).contains(&"sec62/62(a)(15)".to_string()));
        assert_eq!(r["assumed"], json!([]));
        let asked: BTreeSet<&str> = told["denied"].as_array().unwrap().iter().map(|d| d["pred"].as_str().unwrap()).collect();
        assert!(!asked.contains("distance_to_new_work_217"), "{:?}", asked);
    })
}

#[test]
fn jury_pay_remitted_to_the_employer() {
    deep(|| {
        // $62,000 wages and $600 from the court for jury duty, handed over to the employer that
        // paid the wages for the time: the $600 is gross income and comes off again under
        // 62(a)(13), as section 162(a) allows it, so the tax is that on the wages alone
        let (r, told) = interview(2018, &single_and(vec![
            ("income_item(you, 2018, ?, ?)", give(json!(["you", "2018", "other", "county_court"]), "600")),
            ("jury_pay_remitted(you, you, 2018)", give(Json::Null, "600"))]), vec![]);
        assert_eq!(decided_amount(&r), (json!(true), json!("$6,939.50")));
        assert!(labels(&r).contains(&"sec162/162(a)-jury-pay".to_string()));
        assert!(labels(&r).contains(&"sec62/62(a)(13)".to_string()));
        assert_eq!(r["assumed"], json!([]));
        // after 1990 the employer's requiring it, which former section 220 asked, is not asked
        let asked: BTreeSet<&str> = told["denied"].as_array().unwrap().iter().map(|d| d["pred"].as_str().unwrap()).collect();
        assert!(!asked.contains("jury_remittance_required"), "{:?}", asked);
    })
}

#[test]
fn a_head_of_household_named_as_the_rules_ask() {
    deep(|| {
        let (r, _) = interview(2018, &answers(vec![
            ("individual(you)", YES),
            ("income_item(you, 2018, ?, ?)", give(json!(["you", "2018", "compensation", "wages"]), "78,000")), // less $18,000
            ("own_home(you, ?, 2018)", Some((json!(["you", "Our home", "2018"]), Json::Null))),
            ("household_cost(you, ?, 2018)", give(json!(["you", "our_home", "2018"]), "24,000")), // asked in the same round
            ("cost_furnished(you, our_home, 2018)", give(Json::Null, "15,000")),
            ("abode_over_half(you, our_home, ?, 2018)", Some((json!(["you", "our_home", "sol", "2018"]), Json::Null))),
            ("relationship_152(you, sol)", give(Json::Null, "son_or_daughter")),
            ("born(sol)", give(Json::Null, "2010-06-15"))]), vec![]);
        assert_eq!(r["amount"], json!("$7,748.00"));
        let step = r["proof"].as_array().unwrap().iter().find(|s| s.get("label") == Some(&json!("sec2/2(b)(1)"))).unwrap();
        assert!(line_of(&step["path"], &step["line"]).starts_with("rule 2(b)(1) "));
    })
}

#[test]
fn what_is_not_settled_says_so() {
    deep(|| {
        let (r, _) = interview(2026, &answers(vec![
            ("individual(you)", YES),
            ("income_item(you, 2026, ?, ?)", give(json!(["you", "2026", "compensation", "wages"]), "50,000"))]), vec![]);
        assert_eq!(r["decided"], json!(false));
        assert!(r["issues"][0].as_str().unwrap().contains("Pub. L. 119-21"));
    })
}

#[test]
fn what_was_published_settles_a_later_year() {
    deep(|| {
        // the price indexes adjust the standard deduction to $14,600, and the Tax Table gives the tax
        // on $35,400; neither is in the ledger the page shows
        let (r, _) = interview(2024, &answers(vec![
            ("individual(you)", YES),
            ("income_item(you, 2024, ?, ?)", give(json!(["you", "2024", "compensation", "wages"]), "50,000"))]), vec![]);
        assert_eq!(r["amount"], json!("$4,019.00"));
        assert!(!r["ledger"].as_str().unwrap().contains("consumer_price_index"));
        assert!(labels(&r).iter().any(|l| l.starts_with("sec3/")));
    })
}

#[test]
fn the_presets_are_direct_files_scenarios() {
    deep(|| {
        let presets: Json = serde_json::from_str(&std::fs::read_to_string(root().join("site").join("presets.json")).unwrap()).unwrap();
        let p = presets.as_array().unwrap().iter().find(|p| p["name"] == "ticket-4893").unwrap();
        // its answers, and nothing answered no: what is still asked may be left blank
        let r = ask(&json!({"year": 2024, "facts": p["facts"], "denied": p["denied"]}));
        assert_eq!(p["denied"], json!([]));
        assert!(r["questions"].as_array().unwrap().iter().all(|q| q["required"] == json!(false)));
        assert_eq!((&r["amount"], &p["tax"]), (&json!("$813.00"), &json!("$813")));
    })
}

#[test]
fn two_employers() {
    deep(|| {
        // wages from two employers are asked for one after the other, and are taxed as the one $62,000 was
        let mut told = json!({"year": 2018, "facts": [
            {"pred": "individual", "args": ["you"], "value": null},
            {"pred": "income_item", "args": ["you", "2018", "compensation", "Acme Corp."], "value": "30,000"}],
            "denied": []});
        let r = ask(&told);
        let more = r["questions"].as_array().unwrap().iter()
            .find(|q| q["key"] == "income_item(you, 2018, ?, ?)").unwrap();
        assert_eq!(more["more"], json!(true));
        assert_eq!(more["given"], json!([{"args": ["compensation", "acme_corp"], "value": "$30,000.00"}]));
        assert_eq!(r["names"], json!(["acme_corp"]));
        let (r, _) = interview(2018, &answers(vec![("individual(you)", YES)]), vec![
            json!({"pred": "income_item", "args": ["you", "2018", "compensation", "acme"], "value": "30,000"}),
            json!({"pred": "income_item", "args": ["you", "2018", "compensation", "bolt"], "value": "32,000"})]);
        assert_eq!(decided_amount(&r), (json!(true), json!("$6,939.50")));
        // the same payer twice is refused, not added up
        told["facts"].as_array_mut().unwrap()
            .push(json!({"pred": "income_item", "args": ["you", "2018", "compensation", "acme corp"], "value": "1"}));
        assert!(ask(&told)["problem"].as_str().unwrap().contains("answered twice"));
    })
}

#[test]
fn the_question_in_words() {
    deep(|| {
        let r = ask(&json!({"year": 2018, "facts": [], "denied": []}));
        let income = r["questions"].as_array().unwrap().iter()
            .find(|q| q["key"] == "income_item(you, 2018, ?, ?)").unwrap();
        // income is asked for once, as a list of items, each of a kind chosen from section 61(a)'s
        let text = income["text"].as_str().unwrap();
        assert_eq!(text, "In 2018, what income did you receive? Each item: its kind, who paid it, and how much.");
        let kind = &income["args"][2];
        assert_eq!((&kind["name"], &kind["kind"], &kind["value"]), (&json!("Kind"), &json!("choice"), &Json::Null));
        assert_eq!(kind["choices"].as_array().unwrap().len(), 13);
        let source = &income["args"][3];
        assert_eq!((&source["name"], &source["kind"]), (&json!("Source"), &json!("name")));
        let describe = source["describe"].as_str().unwrap();
        assert!(describe.starts_with("who paid it"), "{}", describe);
        assert_eq!(income.get("none"), Some(&Json::Null)); // none is no income of the kind, and says so
    })
}

#[test]
fn what_none_means() {
    deep(|| {
        // the taxable year is worked out by section 441, from two questions: each offers first the
        // answer nearly everyone gives, the calendar year and a full year, and saying it is answering none
        let mut told = json!({"year": 2018, "facts": [
            {"pred": "individual", "args": ["you"], "value": null},
            {"pred": "parent_alive_at_close", "args": ["you", "2018"], "value": null},
            {"pred": "born", "args": ["you"], "value": "2002-04-02"}],
            "denied": []});
        let mut asked: HashMap<String, Json> = HashMap::new();
        let mut r = Json::Null;
        for _ in 0..12 {
            r = ask(&told);
            let questions = r["questions"].as_array().unwrap();
            if questions.is_empty() {
                break;
            }
            for q in questions {
                asked.insert(q["pred"].as_str().unwrap().to_string(), q.clone());
                told["denied"].as_array_mut().unwrap().push(json!({"pred": q["pred"], "pattern": values_of(q)}));
            }
        }
        let (fiscal, short) = (&asked["fiscal_year"], &asked["short_return"]);
        assert_eq!((fiscal["text"].as_str().unwrap().split('?').next().unwrap(), &fiscal["none"]),
                   ("Are your books kept on a fiscal year: 12 months ending on the last day of a month other than December",
                    &json!("No: the calendar year")));
        let choices: Vec<&str> = fiscal["value"]["choices"].as_array().unwrap().iter().map(|c| c["label"].as_str().unwrap()).collect();
        assert_eq!(choices.iter().step_by(10).copied().collect::<Vec<_>>(), ["January", "November"]); // not December
        assert_eq!(short["none"], json!("No: a full year"));
        // what a short year turns on is asked only of one who says the year is short
        for pred in ["died", "ceased_to_exist", "period_changed_to", "year_ends"] {
            assert!(!asked.contains_key(pred), "{}", pred);
        }
        assert_eq!(r["questions"], json!([]));
    })
}

#[test]
fn names_as_typed() {
    assert_eq!(form::to_name("Acme Corp.").unwrap(), "acme_corp");
    assert_eq!(form::to_name("  Bank of  America ").unwrap(), "bank_of_america");
    assert_eq!(form::to_name("AT&T").unwrap(), "at_t");
    for (bad, saying) in [("7-Eleven", "starts with a letter"), ("!!", "starts with a letter"), ("Due", "a word the rules use")] {
        match form::to_name(bad) {
            Ok(name) => panic!("{:?} was taken as {:?}", bad, name),
            Err(e) => assert!(regex::Regex::new(saying).unwrap().is_match(&e), "{:?} does not say {:?}", e, saying),
        }
    }
}

#[test]
fn what_cannot_be_read() {
    deep(|| {
        let bad = json!({"year": 2018, "facts": [
            {"pred": "income_item", "args": ["you", "2018", "compensation", "wages"], "value": "lots"}], "denied": []});
        assert!(ask(&bad)["problem"].as_str().unwrap().contains("not an amount"));
    })
}

/// The labels of the rules a question was come to by, from the goal down.
fn chain(q: &Json) -> Vec<String> {
    q["chain"].as_array().unwrap().iter().map(|c| c["label"].as_str().unwrap().to_string()).collect()
}

#[test]
fn each_question_says_the_way_down_to_it() {
    deep(|| {
        let r = ask(&json!({"year": 2018, "facts": [], "denied": []}));
        assert_eq!(r["goal_pred"], json!("tax_imposed"));
        assert!(line_of(&r["goal_at"]["path"], &r["goal_at"]["line"]).starts_with("term tax_imposed("));
        for q in r["questions"].as_array().unwrap() {
            let steps = q["chain"].as_array().unwrap();
            assert!(!steps.is_empty(), "{}", q["key"]);
            // each step a rule where it is written, and the last the one that asks
            for step in steps {
                let label = step["label"].as_str().unwrap().split_once('/').unwrap().1;
                let line = line_of(&step["path"], &step["line"]);
                assert!(line.starts_with(&format!("rule {} ", label)) || line.starts_with(&format!("table {} ", label)), "{}", line);
            }
            assert_eq!(steps.last().unwrap()["label"], q["needed_by"]["label"]);
        }
        // the first concludes the goal; wages are come to by way of section 62's individual, who has
        // something gross income is worked out from in the year: the items of section 61
        let wages = r["questions"].as_array().unwrap().iter()
            .find(|q| q["key"] == json!("income_item(you, 2018, ?, ?)")).unwrap();
        let way = chain(wages);
        assert!(way.contains(&"sec62/individual".to_string()) && way.contains(&"sec61/items".to_string()), "{:?}", way);
        assert_eq!(way.last().unwrap(), "sec61/61(a)(1)");
    })
}

#[test]
fn any_term_can_be_the_goal() {
    deep(|| {
        // a term of section 32, which section 1 does not use: its file is used for the form
        let goal = json!({"pred": "earned_income_32", "args": ["you", "2024"]});
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [], "denied": []}));
        assert_eq!(r["goal"], json!("earned_income_32(you, 2024)"));
        assert!(r["ledger"].as_str().unwrap().contains("use rules.title26.sec32\n"));
        assert!(line_of(&r["goal_at"]["path"], &r["goal_at"]["line"]).starts_with("term earned_income_32("));
        let wages = r["questions"].as_array().unwrap().iter()
            .find(|q| q["key"] == json!("income_item(you, 2024, ?, ?)")).unwrap();
        assert!(chain(wages)[0].starts_with("sec32/"), "{:?}", chain(wages));
        // answered, it comes to the earned income, with its proof
        let (r, _) = interview_toward(2024, goal, &answers(vec![
            ("individual(you)", YES),
            ("income_item(you, 2024, ?, ?)", give(json!(["you", "2024", "compensation", "wages"]), "12,000")),
            ("wages_includible(you, 2024)", give(json!(["you", "2024"]), "12,000"))]), vec![]);
        assert_eq!(decided_amount(&r), (json!(true), json!("$12,000.00")));
        assert!(labels(&r).iter().any(|l| l.starts_with("sec32/")));
        assert_eq!(r["found"].as_array().unwrap().len(), 1);
    })
}

#[test]
fn a_goal_known_without_asking() {
    deep(|| {
        let r = ask(&json!({"year": 2024, "goal": {"pred": "exemption_amount_151", "args": ["2024"]}, "facts": [], "denied": []}));
        assert!(r["questions"].as_array().unwrap().is_empty());
        assert_eq!((&r["decided"], &r["holds"], &r["amount"]), (&json!(true), &json!(true), &json!("$5,050.00")));
        assert_eq!(r["valued"], json!(true));
        let r = ask(&json!({"year": 2024, "goal": {"pred": "qualifying_child", "args": ["you", "ann", "2024"]}, "facts": [], "denied": []}));
        assert_eq!(r["valued"], json!(false));
    })
}

#[test]
fn a_goal_with_an_argument_left_open() {
    deep(|| {
        let r = ask(&json!({"year": 2024, "goal": {"pred": "qualifying_child", "args": ["you", null, "2024"]},
                            "facts": [], "denied": []}));
        assert_eq!(r["goal"], json!("qualifying_child(you, ?, 2024)"));
        assert!(!r["questions"].as_array().unwrap().is_empty());
        // no one named: nobody is a qualifying child, and nothing is left to ask
        let denied: Vec<Json> = r["questions"].as_array().unwrap().iter()
            .map(|q| json!({"pred": q["pred"], "pattern": values_of(q)})).collect();
        let r = ask(&json!({"year": 2024, "goal": {"pred": "qualifying_child", "args": ["you", null, "2024"]},
                            "facts": [], "denied": denied}));
        assert!(r["questions"].as_array().unwrap().is_empty());
        assert_eq!(r["found"], json!([]));
    })
}

#[test]
fn any_fact_stated_counts() {
    deep(|| {
        // any fact may be stated: one of section 32, which section 1 does not use, toward the tax,
        // and the ledger uses the file that declares it, so that it is in the ledger, not refused
        let kim = json!({"pred": "qualifying_child_32", "args": ["you", "kim", "2024"]});
        let r = ask(&json!({"year": 2024, "facts": [kim.clone()], "denied": []}));
        assert_eq!(r["problem"], Json::Null);
        let ledger = r["ledger"].as_str().unwrap();
        assert!(ledger.contains("use rules.title26.sec32\n") && ledger.contains("event qualifying_child_32(you, kim, 2024)"), "{}", ledger);
        // a name no rules declare is still not taken
        let r = ask(&json!({"year": 2024, "facts": [{"pred": "no_such_fact", "args": []}], "denied": []}));
        assert_eq!(r["problem"], json!("no fact no_such_fact"));
        // on the way to its own goal, it counts: unmarried, kim is asked about next
        let goal = json!({"pred": "counted_child", "args": ["you", "2024", null]});
        let unmarried = json!({"pred": "child_married", "pattern": ["you", "kim", "2024"]});
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [kim], "denied": [unmarried]}));
        assert_eq!(keys(&r), vec!["listed_on_return_32(you, kim, 2024)"]);
        // a name no term declares is written where the rule that concludes it is
        assert!(line_of(&r["goal_at"]["path"], &r["goal_at"]["line"]).starts_with("rule 32(c)(3)(D)(i) "));
    })
}

#[test]
fn a_term_worked_out_only_when_asked_of_is_found_for_an_open_argument() {
    deep(|| {
        // age_at_close is worked out for the arguments it is asked of: left open, it is asked of
        // each the answers name, and comes to the age of the person born
        let goal = json!({"pred": "age_at_close", "args": [null, "2024"]});
        let born = json!({"pred": "born", "args": ["you"], "value": "1990-06-15"});
        let denied = json!([{"pred": "fiscal_year", "pattern": ["you", "2024"]}, {"pred": "short_return", "pattern": ["you", "2024"]}]);
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [born], "denied": denied}));
        assert!(r["questions"].as_array().unwrap().is_empty());
        let found: Vec<(Json, Json)> = r["found"].as_array().unwrap().iter().map(|f| (f["shown"].clone(), f["amount"].clone())).collect();
        assert_eq!(found, vec![(json!("age_at_close(you, 2024)"), json!("34"))]);
    })
}

#[test]
fn what_each_rule_on_the_way_binds() {
    deep(|| {
        // the rule for an age, where it stops to ask for the birthday, and where it holds: with the
        // birthday, the taxable year's questions may be left blank, and it holds so
        let goal = json!({"pred": "age_at_close", "args": ["you", "2024"]});
        let born = json!({"pred": "born", "args": ["you"], "value": "1990-06-15"});
        let env_of = |r: &Json, label: &str| r["bound"].as_array().unwrap().iter().find(|b| b["label"] == json!(label)).map(|b| b["env"].clone());
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [], "denied": []}));
        assert_eq!(env_of(&r, "sec1/age"), Some(json!({"P": "you", "Y": "2024"})));
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [born], "denied": []}));
        assert_eq!(env_of(&r, "sec1/age"), Some(json!({"P": "you", "Y": "2024", "Born": "1990-06-15", "End": "2024-12-31", "Years": "34"})));
    })
}

#[test]
fn a_goal_the_rules_cannot_take() {
    deep(|| {
        let r = ask(&json!({"year": 2024, "goal": {"pred": "no_such_term", "args": []}, "facts": [], "denied": []}));
        assert_eq!(r["goal_problem"], json!(true));
        assert!(r["problem"].as_str().unwrap().contains("no_such_term"));
        let r = ask(&json!({"year": 2024, "goal": {"pred": "earned_income_32", "args": ["you"]}, "facts": [], "denied": []}));
        assert_eq!(r["problem"], json!("earned_income_32 takes 2 arguments, not 1"));
    })
}

#[test]
fn a_goal_named_as_typed_is_the_name_its_answers_name() {
    deep(|| {
        // Brandon typed into the goal is the name brandon, as an answer of born writes it
        let goal = json!({"pred": "age_at_close", "args": ["Brandon", "2024"]});
        let born = json!({"pred": "born", "args": ["Brandon"], "value": "1990-06-15"});
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [born], "denied": []}));
        assert_eq!(r["goal_args"], json!(["brandon", "2024"]));
        assert!(r["questions"].as_array().unwrap().iter().all(|q| q["pred"] != json!("born")));
    })
}

#[test]
fn a_date_mistyped_is_not_taken() {
    deep(|| {
        // a year of five digits, as a date picker typed into wrongly gives, is not a date
        let goal = json!({"pred": "age_at_close", "args": ["you", "2024"]});
        let born = json!({"pred": "born", "args": ["you"], "value": "50310-12-08"});
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [born], "denied": []}));
        assert_eq!(r["problem"], json!("not a date: 50310-12-08"));
    })
}

#[test]
fn which_premises_of_each_rule_hold() {
    deep(|| {
        // the rule for an age: while the birthday is asked, none of it holds; once it is answered,
        // every line of its body, the taxable year's questions left blank
        let goal = json!({"pred": "age_at_close", "args": ["you", "2024"]});
        let born = json!({"pred": "born", "args": ["you"], "value": "1990-06-15"});
        let held = |r: &Json, label: &str| r["bound"].as_array().unwrap().iter().find(|b| b["label"] == json!(label)).map(|b| b["held"].clone());
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [], "denied": []}));
        assert_eq!(held(&r, "sec1/age"), Some(json!([])));
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [born], "denied": []}));
        assert_eq!(held(&r, "sec1/age"), Some(json!([0, 1, 2, 3, 4])));
        // and the rule for the year's last day it rests on, both its premises
        assert_eq!(held(&r, "sec441/441(d)-end"), Some(json!([0, 1])));
    })
}

#[test]
fn a_month_by_its_name() {
    deep(|| {
        // a Month taken as a number is answered by its name as well: March is 3, sept. is 9
        let goal = json!({"pred": "student_152f2", "args": ["you", "you", "2024"]});
        let month = |m: &str| json!({"pred": "full_time_student", "args": ["you", "you", "2024", m]});
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [month("March"), month("sept."), month("12")], "denied": []}));
        let months: Vec<Json> = r["facts"].as_array().unwrap().iter().map(|f| f["args"][3].clone()).collect();
        assert_eq!(months, vec![json!("3"), json!("9"), json!("12")]);
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [month("Marchy")], "denied": []}));
        assert!(r["problem"].as_str().unwrap().starts_with("not a number"));
    })
}

#[test]
fn which_questions_must_be_answered() {
    deep(|| {
        // an age needs the birthday: left blank, the age is nothing; the taxable year's questions
        // may be left blank, since the calendar year is taken
        let goal = json!({"pred": "age_at_close", "args": ["you", "2024"]});
        let required = |r: &Json| r["questions"].as_array().unwrap().iter()
            .map(|q| (q["key"].as_str().unwrap().to_string(), q["required"] == json!(true))).collect::<Vec<_>>();
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [], "denied": []}));
        assert_eq!(required(&r), vec![("born(you)".to_string(), true)]);
        let born = json!({"pred": "born", "args": ["you"], "value": "1990-06-15"});
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [born], "denied": []}));
        assert_eq!(required(&r), vec![("fiscal_year(you, 2024)".to_string(), false), ("short_return(you, 2024)".to_string(), false)]);
        // tax is imposed on an individual, a corporation, an estate or a trust: none of them alone is needed
        let r = ask(&json!({"year": 2024, "goal": {"pred": "tax_imposed", "args": ["you", "2024"]}, "facts": [], "denied": []}));
        assert!(required(&r).iter().any(|(k, req)| k == "individual(you)" && !req));
    })
}

#[test]
fn what_the_goal_comes_to_with_what_may_be_left_blank() {
    deep(|| {
        // with the birthday, the age is 34, the taxable year's questions still open but not needed
        let goal = json!({"pred": "age_at_close", "args": ["you", "2024"]});
        let born = json!({"pred": "born", "args": ["you"], "value": "1990-06-15"});
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [born], "denied": []}));
        assert_eq!(r["questions"].as_array().unwrap().len(), 2);
        assert_eq!((r["decided"].clone(), r["amount"].clone()), (json!(true), json!("34")));
        // without it, nothing is concluded yet
        let r = ask(&json!({"year": 2024, "goal": goal, "facts": [], "denied": []}));
        assert!(r.get("decided").is_none());
    })
}
