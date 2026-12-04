//! The document's example: Ana's wages from Acme, and what is owed of them.

mod common;

use bracton::engine::{Model, Suppose};
use bracton::proof::{compare_models, verify};
use bracton::values::{show, Value};
use common::*;

#[test]
fn document_example() {
    deep(|| {
        let mut m = model_of(&ana().join("ledger.brac"));
        let cell = m.cell("owes", &wages()).unwrap();
        let w = m.winner(&cell).unwrap();
        assert_eq!(m.insts[w].value, Some(usd("1470")));
        assert_eq!(m.insts[w].due, Some(day(2026, 11, 13)));
        verify(&mut m, w).unwrap();
    })
}

#[test]
fn stops_and_asks() {
    deep(|| {
        let mut m = model_of(&ana().join("unanswered.brac"));
        let cell = m.cell("owes", &wages()).unwrap();
        assert!(m.undecided(&cell));
        let asked: Vec<String> = m.open_issues().iter().map(|i| show(&i.args[2])).collect();
        assert_eq!(asked, ["computer_employee", "lawyer_or_doctor", "outside_sales", "teacher"]);
    })
}

#[test]
fn each_answer() {
    deep(|| {
        let p = load(&ana().join("unanswered.brac"));
        let asked: Vec<_> = Model::new(p.clone(), None, Suppose::new()).open_issues().iter()
            .map(|i| (i.pred.clone(), i.args.clone())).collect();
        for yes in std::iter::once(None).chain(asked.iter().map(Some)) {
            let suppose: Suppose = asked.iter().map(|k| (k.clone(), Value::Bool(Some(k) == yes))).collect();
            let mut m = Model::new(p.clone(), None, suppose);
            assert_eq!(winner_value(&mut m, "owes", &wages()), usd(if yes.is_some() { "1380" } else { "1470" }));
        }
    })
}

#[test]
fn does_not_ask_what_does_not_matter() {
    deep(|| {
        let mut m = model_of(&ana().join("november.brac"));
        assert_eq!(winner_value(&mut m, "owes", &wages()), usd("1470"));
        assert!(m.open_issues().is_empty());
    })
}

#[test]
fn reconcile_names_the_step() {
    deep(|| {
        let mut a = model_of(&ana().join("acme.brac"));
        let mut b = model_of(&ana().join("ana.brac"));
        let first = compare_models(&mut a, &mut b, "owes", &wages());
        let mut kinds: Vec<(String, String)> = first.iter()
            .map(|d| (d.kind.to_string(), d.what.split('(').next().unwrap().to_string())).collect();
        kinds.sort();
        kinds.dedup();
        assert_eq!(kinds, [("fact".to_string(), "hours".to_string()), ("judgment".into(), "exempt_capacity".into())]);
        let second = compare_models(&mut a, &mut b, "owes", &wages_of(date(2026, 11, 9)));
        assert_eq!(second.iter().map(|d| d.kind).collect::<Vec<_>>(), ["judgment"]);
    })
}

#[test]
fn month() {
    deep(|| {
        let mut m = model_of(&ana().join("november.brac"));
        let left = |m: &mut Model, week: (i32, u32, u32)| winner_value(m, "outstanding", &wages_of(date(week.0, week.1, week.2)));
        assert_eq!(left(&mut m, (2026, 11, 2)), usd("0"));
        // The release does not work: the power is taken away for overtime weeks.
        assert_eq!(left(&mut m, (2026, 11, 16)), usd("22.99"));
        let mut tax = sym(&["acme", "irs", "employment_tax"]);
        tax.push(day(2026, 12, 15));
        assert_eq!(winner_value(&mut m, "owes", &tax), usd("836.35"));
    })
}

#[test]
fn as_of() {
    deep(|| {
        let mut m = Model::new(load(&ana().join("november.brac")), Some(date(2026, 11, 10)), Suppose::new());
        assert_eq!(winner_value(&mut m, "outstanding", &wages()), usd("1246.26"));
        assert!(m.cell("owes", &wages_of(date(2026, 11, 9))).is_none());
    })
}

#[test]
fn every_proof_checks() {
    deep(|| {
        let mut files: Vec<_> = std::fs::read_dir(ana()).unwrap().flatten().map(|e| e.path())
            .filter(|p| p.extension().map(|e| e == "brac").unwrap_or(false)).collect();
        files.sort();
        for f in files {
            let mut m = model_of(&f);
            let winners: Vec<usize> = m.tables.values().flat_map(|t| t.values()).filter_map(|c| m.winner(c)).collect();
            for w in winners {
                verify(&mut m, w).unwrap_or_else(|e| panic!("{}: {:?}", f.display(), e));
            }
        }
    })
}

#[test]
fn settled_cases() {
    deep(|| {
        let mut paths: Vec<_> = std::fs::read_dir(root().join("cases")).unwrap().flatten().map(|e| e.path())
            .filter(|p| p.extension().map(|e| e == "brac").unwrap_or(false))
            .filter(|p| std::fs::read_to_string(p).unwrap().starts_with("case ")).collect();
        paths.sort();
        assert_eq!(paths.len(), 8);
        for p in paths {
            let (_, failures) = bracton::cli::run_case(&p).unwrap();
            assert!(failures.is_empty(), "{}: {:?}", p.display(), failures);
        }
    })
}
