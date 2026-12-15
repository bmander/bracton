//! The same ledger, read directly, through the interview, and in a checked proof.
mod common;

use bracton::engine::{Absence, Ground, Model};
use bracton::interview::Interview;
use bracton::proof::{render, unmet, verify, Of};
use bracton::values::Value;
use common::*;
use serde_json::{json, Value as Json};

const LAW: &str = r#"
fact filed(P)
    attested by P
fact exempt(P)
    attested by P
fact fee(P) = Amount: USD
    attested by P
    otherwise $10
term due_now(P) = Amount: USD otherwise $0
rule charge
    due_now(P) = A
    when
        filed(P)
        not exempt(P)
        fee(P) = A
rule free
    free(P)
    when
        filed(P)
        exempt(P)
rule bill
    owes(P, :city, :fee, 2026) = A due 2026-12-31
    when
        filed(P)
        due_now(P) = A
        A > $0
"#;

const FILED: &str = "event filed(ana) on 2026-01-01 attested by ana\n";
const DENIED: &str = "event not exempt(ana) on 2026-01-02 attested by ana via \"statement\"\n";

fn winner(m: &mut Model, pred: &str) -> usize {
    let c = m.cell_or_otherwise(pred, &[s("ana")]).unwrap();
    let i = m.winner(&c).expect("decided");
    verify(m, i).unwrap();
    i
}

#[test]
fn silence_is_neither_yes_nor_no() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(LAW, FILED, None);
        for pred in ["exempt", "free", "due_now"] {
            assert_eq!(value(&mut m, pred, &[s("ana")]), Holds::Undecided);
            let mut interview = Interview::new(&mut m);
            let qs = interview.questions(pred, &[Some(s("ana"))]);
            assert_eq!(qs.len(), 1);
            assert_eq!(&*qs[0].pred, "exempt");
        }
        let cases = format!("case books\nuse \"rules.brac\"\n{FILED}expect undecided exempt(ana)\nexpect undecided due_now(ana)\n");
        assert!(unmet(&mut model_of(&f.write("case.brac", &cases))).is_empty());
        let wrong = cases.replace("undecided exempt", "no exempt");
        assert_eq!(unmet(&mut model_of(&f.write("case.brac", &wrong))).len(), 1);
        assert_eq!(m.open_issues()[0].kind, "missing");
    })
}

#[test]
fn no_is_attested_and_checked_just_like_yes() {
    deep(|| {
        let f = Files::new();
        let events = format!("{FILED}{DENIED}");
        let mut m = f.model(LAW, &events, None);
        assert_eq!(value(&mut m, "exempt", &[s("ana")]), Holds::Value(Value::Bool(false)));
        let id = winner(&mut m, "due_now");
        let lines = render(&mut m, Of::Inst(id)).join("\n");
        assert!(lines.contains("exempt(ana) = no") && lines.contains("ana (statement)"), "{lines}");
        assert!(lines.contains("fee(ana) = $10.00    [nothing stated: the value otherwise]"), "{lines}");
        assert!(Interview::new(&mut m).questions("due_now", &[Some(s("ana"))]).is_empty());
        let mut output = vec![];
        let path = f.dir.join("ledger.brac");
        assert_eq!(bracton::cli::main(&["audit".into(), path.display().to_string()], &mut output, &mut vec![]), 0);
        let report = String::from_utf8(output).unwrap();
        assert!(report.contains("exempt(ana) = no") && report.contains("otherwise"), "{report}");
        let mut early = f.model(LAW, &events, Some(date(2026, 1, 1)));
        assert_eq!(value(&mut early, "due_now", &[s("ana")]), Holds::Undecided);
        let mut wrong = f.model(LAW, &events.replace("by ana via", "by bob via"), None);
        assert_eq!(value(&mut wrong, "due_now", &[s("ana")]), Holds::Undecided);
        let mut disputed = f.model(LAW, &(events + "event exempt(ana) on 2026-01-03 attested by ana\n"), None);
        assert_eq!(value(&mut disputed, "due_now", &[s("ana")]), Holds::Undecided);
    })
}

#[test]
fn a_default_is_rebuttable_and_its_proof_cannot_be_forged() {
    deep(|| {
        let f = Files::new();
        for word in ["false", "no"] {
            let rules = LAW.replace("fact exempt(P)", &format!("fact exempt(P)\n    otherwise {word}"));
            let mut m = f.model(&rules, FILED, None);
            let id = winner(&mut m, "due_now");
            assert!(Interview::new(&mut m).questions("due_now", &[Some(s("ana"))]).is_empty());
            let lines = render(&mut m, Of::Inst(id)).join("\n");
            assert!(lines.contains("otherwise is no"), "{lines}");
            let Ground::Absent { basis, .. } = &mut m.insts[id].premises[1] else { panic!() };
            *basis = Absence::Closed;
            assert!(verify(&mut m, id).is_err());
            let mut rebutted = f.model(&rules, &format!("{FILED}event exempt(ana) on 2026-01-02 attested by ana\n"), None);
            assert_eq!(value(&mut rebutted, "due_now", &[s("ana")]), Holds::Value(usd("0")));
        }
    })
}

#[test]
fn a_negative_pattern_closes_only_its_own_list() {
    deep(|| {
        let f = Files::new();
        let law = r#"
fact item(P, Kind) = N: number
    attested by P
term total(P) = N: number
rule total
    total(P) = sum of item(P, _)
    when
        P = :ana
term small(P)
rule small
    small(P)
    when
        not item(P, K) = N where N > 10 and K != :gift
"#;
        let item = "event item(ana, wages) = 5 on 2026-01-01 attested by ana\n";
        let mut m = f.model(law, item, None);
        assert_eq!(value(&mut m, "small", &[s("ana")]), Holds::Undecided);
        assert!(Interview::new(&mut m).questions("small", &[Some(s("ana"))])[0].more);
        let mut closed = f.model(law, &format!("{item}event not item(ana, _) on 2026-01-02 attested by ana\n"), None);
        let id = winner(&mut closed, "small");
        assert!(render(&mut closed, Of::Inst(id)).join("\n").contains("not item(ana, _)"));
        let sum = winner(&mut closed, "total");
        assert_eq!(closed.insts[sum].value, Some(int(5)));
        assert!(render(&mut closed, Of::Inst(sum)).join("\n").contains("not item(ana, _)"));
        let Ground::Total { completion, .. } = closed.insts[sum].premises.last_mut().unwrap() else { panic!() };
        *completion = None;
        assert!(verify(&mut closed, sum).is_err());
        assert_eq!(value(&mut closed, "item", &[s("ana"), s("wages")]), Holds::Value(int(5)));
        assert_eq!(value(&mut closed, "small", &[s("bob")]), Holds::Undecided);
        let mut conflict = f.model(law, &format!("{item}event not item(ana, wages) on 2026-01-02 attested by ana\n"), None);
        assert_eq!(value(&mut conflict, "item", &[s("ana"), s("wages")]), Holds::Undecided);
        f.refused(law, "event not item(ana) on 2026-01-01 attested by ana\n", "wrong number");
    })
}

#[test]
fn the_downloaded_ledger_reproduces_the_interview_without_side_data() {
    deep(|| {
        let f = Files::new();
        f.write("bracton.toml", "name = \"books\"\ndescription = \"test\"\nbracton = \"0.1\"\n");
        f.write("rules/law.brac", &format!("public law\n{LAW}"));
        let mut req = json!({"year": 2026, "entry": "rules.law", "rules_dirs": ["rules"],
            "goal": {"pred": "due_now", "args": ["ana"]}, "facts": [{"pred":"filed","args":["ana"]}]});
        let ask = |req: &Json| -> Json {
            serde_json::from_str(&bracton::form::ask(&f.dir, &req.to_string()).unwrap()).unwrap()
        };
        let first = ask(&req);
        assert_ne!(first["decided"], true);
        assert_eq!(first["questions"][0]["pred"], "exempt");
        req["facts"].as_array_mut().unwrap().push(json!({"pred":"exempt","args":["ana"],"negative":true}));
        let r = ask(&req);
        assert_eq!(r["questions"], json!([]));
        assert_eq!(r["amount"], "$10.00");
        let ledger = r["ledger"].as_str().unwrap();
        assert!(ledger.contains("event not exempt(ana) on 2027-04-15 attested by ana"));
        let mut replay = model_of(&f.write("saved.brac", ledger));
        let id = winner(&mut replay, "due_now");
        assert_eq!(replay.insts[id].value, Some(usd("10")));
    })
}

#[test]
fn a_missing_amount_a_denial_and_a_zero_are_distinct() {
    deep(|| {
        let f = Files::new();
        let law = r#"
fact amount(P) = N: number
    attested by P
term no_entry(P)
rule no_entry
    no_entry(P)
    when
        not amount(P) = _
"#;
        let denied = "event not amount(ana) on 2026-01-02 attested by ana via \"report\"\n";
        let mut missing = f.model(law, "", None);
        for pred in ["amount", "no_entry"] {
            assert_eq!(value(&mut missing, pred, &[s("ana")]), Holds::Undecided);
        }
        let mut none = f.model(law, denied, None);
        assert_eq!(value(&mut none, "amount", &[s("ana")]), Holds::Nothing);
        let id = winner(&mut none, "no_entry");
        assert!(render(&mut none, Of::Inst(id)).join("\n").contains("not amount(ana)    [attested by ana (report)"));
        assert!(Interview::new(&mut none).questions("amount", &[Some(s("ana"))]).is_empty());
        let mut early = f.model(law, denied, Some(date(2026, 1, 1)));
        assert_eq!(value(&mut early, "no_entry", &[s("ana")]), Holds::Undecided);
        let mut wrong = f.model(law, &denied.replace("by ana", "by bob"), None);
        assert_eq!(value(&mut wrong, "no_entry", &[s("ana")]), Holds::Undecided);
        let mut zero = f.model(law, "event amount(ana) = 0 on 2026-01-01 attested by ana\n", None);
        assert_eq!(value(&mut zero, "no_entry", &[s("ana")]), Holds::Nothing);
        assert_eq!(value(&mut zero, "amount", &[s("ana")]), Holds::Value(int(0)));
        let mut closed = f.model(&law.replace("attested by P", "attested by P\n    otherwise absent"), "", None);
        let id = winner(&mut closed, "no_entry");
        assert!(render(&mut closed, Of::Inst(id)).join("\n").contains("otherwise absent"));
    })
}
