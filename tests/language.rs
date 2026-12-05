//! What the language says more shortly: tables that fail loudly, rows for any value, premises
//! that ask only whether there is a value, keys taken from the rule set aside, and file types.

mod common;

use bracton::engine::{Issues, Model};
use bracton::interview::Interview;
use bracton::lang::{self, LangError, Program};
use bracton::proof::{render, render_with_rules, unmet, verify, Of};
use bracton::values::Value;
use common::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Whether something holds: nothing is false, an open question true.
fn truthy(h: &Holds) -> bool {
    match h {
        Holds::Nothing => false,
        Holds::Undecided => true,
        Holds::Value(v) => !matches!(v, Value::Bool(false)) && *v != Value::int(0),
    }
}

/// The value that holds, written out; "None" if nothing does, "undecided" if it turns on a question.
fn shown(h: Holds) -> String {
    match h {
        Holds::Nothing => "None".into(),
        Holds::Undecided => "undecided".into(),
        Holds::Value(v) => v.to_string(),
    }
}

fn cell_of(m: &mut Model, pred: &str, args: &[Value]) -> bracton::engine::Cell {
    m.cell(pred, args).unwrap_or_else(|| panic!("no cell {}{:?}", pred, args))
}

fn issues(m: &mut Model, pred: &str, args: &[Value]) -> Issues {
    let c = cell_of(m, pred, args);
    m.cell_issues(&c)
}

fn kinds(m: &mut Model, pred: &str, args: &[Value]) -> BTreeSet<&'static str> {
    issues(m, pred, args).iter().map(|i| i.kind).collect()
}

fn undecided(m: &mut Model, pred: &str, args: &[Value]) -> bool {
    let c = cell_of(m, pred, args);
    m.undecided(&c)
}

fn winner(m: &mut Model, pred: &str, args: &[Value]) -> usize {
    let c = cell_of(m, pred, args);
    m.winner(&c).unwrap_or_else(|| panic!("no winner for {}{:?}", pred, args))
}

fn verify_winner(m: &mut Model, pred: &str, args: &[Value]) {
    let w = winner(m, pred, args);
    verify(m, w).unwrap_or_else(|e| panic!("{}{:?}: {}", pred, args, e));
}

/// The winners of a predicate's cells, each argument and value written out.
fn table(m: &Model, pred: &str, at: usize) -> BTreeMap<String, String> {
    m.cells(pred).unwrap().iter()
        .map(|(k, c)| (k[at].to_string(), m.insts[m.winner(c).unwrap()].value.as_ref().unwrap().to_string()))
        .collect()
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

// ---------------------------------------------------------------- Shorter

#[test]
fn shorter_a_table_that_says_where_it_stops() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact worked(X) = Year\n    attested by X\n",
                            "table rates \"the rate for the year\" otherwise unencoded\n",
                            "    rate(Year) = Rate\n    row 2026 $10\n",
                            "rule 1\n    pay(X) = R\n    when\n        worked(X) = Y\n        rate(Y) = R\n",
                            "rule 2\n    unlisted(X)\n    when\n        worked(X) = Y\n        not rate(Y)\n");
        let mut m = f.model(rules, concat!("event worked(a) = 2026 on 2026-01-01 attested by a\n",
                                           "event worked(b) = 2027 on 2027-01-01 attested by b\n"), None);
        assert_eq!(shown(value(&mut m, "pay", &[s("a")])), "$10.00");
        assert_eq!(value(&mut m, "pay", &[s("b")]), Holds::Undecided);
        let issue = issues(&mut m, "pay", &[s("b")]).into_iter().next().unwrap();
        assert_eq!(issue.text, "not encoded: the rate for the year: rate(2027)");
        // nor does silence make "no rate" true
        assert_eq!(value(&mut m, "unlisted", &[s("b")]), Holds::Undecided);
        assert_eq!(value(&mut m, "unlisted", &[s("a")]), Holds::Nothing);
    })
}

#[test]
fn shorter_rows_for_any_value() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact size(X) = Size\n    attested by X\n",
                            "table multiples\n    multiple(Year, Size) = M\n",
                            "    row 2026 _     2.25\n    row 2027 small 2.25\n    row 2027 large 2.5\n",
                            "    row 2028 _     2.5\n    row 2028 large 3\n",
                            "rule 1\n    m(X, Year) = M\n    when\n        size(X) = S\n        multiple(Year, S) = M\n",
                            "        M > 0\n");
        let m = f.model(rules, "event size(a) = large on 2026-01-01 attested by a\n", None);
        assert_eq!(table(&m, "m", 1), map(&[("2026", "9/4"), ("2027", "5/2"), ("2028", "3")]));
    })
}

#[test]
fn shorter_a_conclusion_for_any_value() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact size(X) = Size\n    attested by X\nfact yr(X) = Y\n    attested by X\n",
                            "rule later \"from 2028, whatever the size\"\n    multiple(Y, _) = 2.5\n",
                            "    when\n        yr(_) = Y\n        Y >= 2028\n",
                            "rule 1\n    m(X) = M\n    when\n        size(X) = S\n        yr(X) = Y\n        multiple(Y, S) = M\n");
        let mut m = f.model(rules, concat!("event size(a) = small on 2026-01-01 attested by a\n",
                                           "event yr(a) = 2030 on 2026-01-01 attested by a\n"), None);
        assert_eq!(shown(value(&mut m, "m", &[s("a")])), "5/2");
    })
}

#[test]
fn shorter_has_a_value() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact pay(X) = A\n    attested by X\n",
                            "rule 1\n    paid(X)\n    when\n        pay(X)\n",
                            "rule 2\n    unpaid(X)\n    when\n        pay(_)\n        X = :b\n        not pay(X)\n");
        let mut m = f.model(rules, "event pay(a) = $5 on 2026-01-01 attested by a\n", None);
        assert!(truthy(&value(&mut m, "paid", &[s("a")])));
        assert!(truthy(&value(&mut m, "unpaid", &[s("b")])));
    })
}

#[test]
fn shorter_yes_or_no_still_means_yes() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact ok(X) = V: yes_or_no\n    attested by X\n",
                            "rule 1\n    fine(X)\n    when\n        ok(X)\n");
        let mut m = f.model(rules, concat!("event ok(a) = no on 2026-01-01 attested by a\n",
                                           "event ok(b) = yes on 2026-01-01 attested by b\n"), None);
        assert_eq!(value(&mut m, "fine", &[s("a")]), Holds::Nothing);
        assert!(truthy(&value(&mut m, "fine", &[s("b")])));
    })
}

#[test]
fn shorter_a_key_from_the_rule_set_aside() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact hours(E, W, Week) = H\n    attested by E\nfact exempt(E, W)\n    attested by E\n",
                            "rule 1 \"overtime\"\n    premium(E, W, Week) = H - 40\n    when\n        hours(E, W, Week) = H\n        H > 40\n",
                            "rule 2 \"not for the exempt\"\n    disapplies 1 for premium(E, W, Week)\n    when\n        exempt(E, W)\n");
        let mut m = f.model(rules, concat!("event hours(a, b, 2026-03-02) = 45 on 2026-03-08 attested by a\n",
                                           "event hours(a, c, 2026-03-02) = 45 on 2026-03-08 attested by a\n",
                                           "event exempt(a, b) on 2026-01-01 attested by a\n"), None);
        assert_eq!(value(&mut m, "premium", &[s("a"), s("b"), day(2026, 3, 2)]), Holds::Nothing);
        assert_eq!(value(&mut m, "premium", &[s("a"), s("c"), day(2026, 3, 2)]), Holds::Value(int(5)));
    })
}

#[test]
fn shorter_a_types_line() {
    deep(|| {
        let f = Files::new();
        let program = f.model(concat!("types Employer: party, Week: date, H: number\n",
                                      "fact hours(Employer, Worker, Week) = H\n    attested by Employer\n",
                                      "fact rate(Employer, Worker) = R: USD\n    attested by Employer\n"), "", None).program;
        let types: Vec<Option<String>> = program.facts["hours"].types.iter().map(|t| t.as_ref().map(|t| t.to_string())).collect();
        assert_eq!(types, [Some("party".to_string()), None, Some("date".to_string())]);
        assert_eq!(program.facts["hours"].value_type.as_ref().unwrap().to_string(), "number");
        f.refuses("types A: party, A: date\n", "given a type twice");
    })
}

#[test]
fn shorter_dates() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact paid(X) = Day\n    attested by X\n",
                            "rule 1\n    due_on(X) = month_end(add_months(quarter_end(D), 1))\n    when\n        paid(X) = D\n");
        let mut m = f.model(rules, concat!("event paid(a) = 2026-08-14 on 2026-08-14 attested by a\n",
                                           "event paid(b) = 2026-12-31 on 2026-12-31 attested by b\n"), None);
        assert_eq!(shown(value(&mut m, "due_on", &[s("a")])), "2026-10-31");
        assert_eq!(shown(value(&mut m, "due_on", &[s("b")])), "2027-01-31");
    })
}

#[test]
fn shorter_when_is_on_a_line_of_its_own() {
    deep(|| {
        let f = Files::new();
        let rule = |rest: &str| format!("fact f(X)\n    attested by X\nrule 1\n    p(X)\n{}", rest);
        f.model(&rule("    when\n        f(X)\n     from 2026-01-01 at 2026-06-01\n"), "", None);
        f.refuses(&rule("    when f(X)\n"), "a line of its own");
        f.refuses(&rule("    when\n    f(X)\n"), "indented under");
        f.refuses(&rule("    when\n"), "no conditions");
    })
}

#[test]
fn shorter_rounding_down() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact got(X) = V\n    attested by X\n",
                            "rule 1\n    kept(X) = floor(V, $50)\n    when\n        got(X) = V\n",
                            "rule 2\n    tens(X) = floor(V / $1, 10)\n    when\n        got(X) = V\n");
        let mut m = f.model(rules, concat!("event got(a) = $1,249.99 on 2026-01-01 attested by a\n",
                                           "event got(b) = $1,250 on 2026-01-01 attested by b\n",
                                           "event got(c) = -$1 on 2026-01-01 attested by c\n",
                                           "event got(d) = 40 on 2026-01-01 attested by d\n"), None);
        let kept: Vec<String> = ["a", "b", "c"].iter().map(|x| shown(value(&mut m, "kept", &[s(x)]))).collect();
        assert_eq!(kept, ["$1,200.00", "$1,250.00", "-$50.00"]);
        assert_eq!(value(&mut m, "tens", &[s("a")]), Holds::Value(int(1240)));
        assert_eq!(kinds(&mut m, "kept", &[s("d")]), BTreeSet::from(["error"])); // a number by dollars
    })
}

#[test]
fn shorter_a_quotation_mark_in_a_string() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact said(X) = Words: text\n    \"what \"\"X\"\" said\"\n    attested by X\n",
                            "rule 1 \"the term \"\"wages\"\" means\"\n    cites \"the term \"\"wages\"\" means\"\n",
                            "    heard(X) = W\n    when\n        said(X) = W\n",
                            "rule 2\n    empty(X) = \"\"\n    when\n        said(X) = _\n");
        let mut m = f.model(rules, "event said(a) = \"no, \"\"never\"\" # not a comment\" on 2026-01-01 attested by a  # one\n", None);
        assert_eq!(value(&mut m, "heard", &[s("a")]), Holds::Value(Value::text("no, \"never\" # not a comment")));
        assert_eq!(value(&mut m, "empty", &[s("a")]), Holds::Value(Value::text("")));
        let rule = &m.program.rules[0];
        assert_eq!((rule.gloss.as_str(), rule.cites[0].words.as_str()), ("the term \"wages\" means", "the term \"wages\" means"));
        assert_eq!(m.program.facts["said"].gloss, "what \"X\" said");
        f.refuses("fact f(X)\n    \"an open \"\"quotation\n    attested by X\n", "cannot read");
    })
}

// ---------------------------------------------------------------- Aggregates

const AGG_RULES: &str = concat!(
    "fact lot(X, Day) = N\n    attested by X\n",
    "rule least\n    least(X) = M\n    when\n        lot(X, _)\n        M = min of lot(X, _)\n",
    "rule most\n    most(X) = M\n    when\n        lot(X, _)\n        M = max of lot(X, _)\n",
    "rule how-many\n    lots(X) = N\n    when\n        lot(X, _)\n        N = count of lot(X, _)\n",
    "rule last\n    last(X) = V\n    when\n        lot(X, _)\n        V = latest of lot(X, D) by D\n",
    "rule early\n    early(X) = V\n    when\n        lot(X, _)\n        V = min of lot(X, D) where D < 2026-02-01\n");
const AGG_EVENTS: &str = concat!(
    "event lot(a, 2026-01-10) = 200 on 2026-01-10 attested by a\n",
    "event lot(a, 2026-03-01) = 150 on 2026-03-01 attested by a\n",
    "event lot(a, 2026-05-01) = 25 on 2026-05-01 attested by a\n");

#[test]
fn aggregates_kinds() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(AGG_RULES, AGG_EVENTS, None);
        let preds = ["least", "most", "lots", "last", "early"];
        let got: Vec<String> = preds.iter().map(|p| winner_value(&mut m, p, &[s("a")]).to_string()).collect();
        assert_eq!(got, ["25", "200", "3", "25", "200"]);
        for p in preds {
            verify_winner(&mut m, p, &[s("a")]);
        }
    })
}

#[test]
fn aggregates_nothing_to_take() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(AGG_RULES, "event lot(a, 2026-03-01) = 150 on 2026-03-01 attested by a\n", None);
        assert!(cell_of(&mut m, "early", &[s("a")]).holding.is_empty()); // it failed: nothing to take
    })
}

#[test]
fn aggregates_an_undecided_member() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(AGG_RULES, &format!("{}event lot(a, 2026-05-01) = 30 on 2026-05-01 attested by a\n", AGG_EVENTS), None);
        assert!(undecided(&mut m, "least", &[s("a")]));
    })
}

// ---------------------------------------------------------------- Amounts

const AMOUNT_RULES: &str = concat!(
    "fact board(E, W) = Cost\n    attested by E\n",
    "judgment fair_value(E, W) = Value: USD \"What is the fair value of the board {E} gives {W}?\"\n",
    "    answered by E\n    open to W\n    settled by :court\n",
    "rule credit\n    credit(E, W) = min(Cost, V)\n    when\n        board(E, W) = Cost\n",
    "        judged fair_value(E, W) = V\n");

#[test]
fn amounts_unanswered_then_answered() {
    deep(|| {
        let f = Files::new();
        let events = "event board(a, b) = $90 on 2026-01-01 attested by a\n";
        let mut m = f.model(AMOUNT_RULES, events, None);
        assert!(undecided(&mut m, "credit", &[s("a"), s("b")]));
        assert_eq!(kinds(&mut m, "credit", &[s("a"), s("b")]), BTreeSet::from(["judgment"]));
        let mut m = f.model(AMOUNT_RULES, &format!("{}answer fair_value(a, b) is $75 on 2026-02-01 by x for a because \"rent nearby\"\n", events), None);
        assert_eq!(winner_value(&mut m, "credit", &[s("a"), s("b")]).to_string(), "$75.00");
        verify_winner(&mut m, "credit", &[s("a"), s("b")]);
    })
}

#[test]
fn amounts_refused() {
    deep(|| {
        let f = Files::new();
        f.refused(AMOUNT_RULES, "answer fair_value(a, b) is yes on 2026-02-01 by x for a because \"y\"\n",
                "answered with a value, not yes or no");
        f.refused(AMOUNT_RULES, "answer fair_value(a, b) is 75 on 2026-02-01 by x for a because \"y\"\n",
                "Value is an amount in USD, not 75");
        f.refuses(&AMOUNT_RULES.replace("judged fair_value(E, W) = V", "judged fair_value(E, W)"),
                  "answered with a value: write judged");
    })
}

// ---------------------------------------------------------------- OverTime
// Something that rests on itself at earlier times: a balance carried from year to year.

const OVER_RULES: &str = concat!(
    "fact earned(X, Year: number) = N\n    attested by X\nfact used(X, Year: number) = N\n    attested by X\n",
    "term balance(X, Year) = N over Year \"what is left at the end of the year\"\n",
    "rule first\n    balance(X, Y) = E - U\n    when\n        earned(X, Y) = E\n        U = sum of used(X, Y)\n",
    "rule carried \"up to 40 carries over\"\n    overrides first\n",
    "    balance(X, Y) = min(Last, 40) + E - U\n    when\n        earned(X, Y) = E\n",
    "        U = sum of used(X, Y)\n        balance(X, Y - 1) = Last\n");
const OVER_EVENTS: &str = concat!(
    "event earned(a, 2025) = 50 on 2025-12-31 attested by a\n",
    "event used(a, 2025) = 5 on 2025-12-31 attested by a\n",
    "event earned(a, 2026) = 40 on 2026-12-31 attested by a\n",
    "event earned(a, 2027) = 10 on 2027-12-31 attested by a\n",
    "event used(a, 2027) = 30 on 2027-12-31 attested by a\n");

fn verify_all(m: &mut Model, pred: &str) {
    let winners: Vec<usize> = m.cells(pred).unwrap().values().map(|c| m.winner(c).unwrap()).collect();
    for w in winners {
        verify(m, w).unwrap_or_else(|e| panic!("{}: {}", pred, e));
    }
}

#[test]
fn over_time_year_on_year() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(OVER_RULES, OVER_EVENTS, None);
        assert_eq!(table(&m, "balance", 1), map(&[("2025", "45"), ("2026", "80"), ("2027", "20")]));
        verify_all(&mut m, "balance");
    })
}

#[test]
fn over_time_only_what_is_earlier() {
    deep(|| {
        let f = Files::new();
        let rules = OVER_RULES.replace("balance(X, Y - 1) = Last", "balance(X, Y) = Last");
        let m = f.model(&rules, OVER_EVENTS, None);
        assert!(m.warnings.iter().any(|w| w.to_string().contains("only earlier values may be read")), "{:?}", m.warnings);
    })
}

#[test]
fn over_time_the_time_first() {
    deep(|| {
        let rules = OVER_RULES.replace(
            "    when\n        earned(X, Y) = E\n        U = sum of used(X, Y)\n        balance(X, Y - 1) = Last\n",
            "    when\n        balance(X, Z) = Last\n        Y = Z + 1\n        earned(X, Y) = E\n        U = sum of used(X, Y)\n");
        Files::new().refuses(&rules, "reads balance before it knows Y");
    })
}

#[test]
fn over_time_not_without_over() {
    deep(|| {
        let f = Files::new();
        f.refuses(&OVER_RULES.replace(" over Year", ""), "circular definition");
        f.refuses(&OVER_RULES.replace("over Year", "over When"), "no argument When");
    })
}

// ---------------------------------------------------------------- Periods

#[test]
fn periods_quarters_and_months() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact paid(X) = Day\n    attested by X\n",
                            "rule 1\n    owes(X, :esd, :premiums, quarter_of(D)) = $10  due month_end(add_months(end(quarter_of(D)), 1))\n",
                            "    when\n        paid(X) = D\n",
                            "rule 2\n    next(X) = quarter_of(D) + 1\n    when\n        paid(X) = D\n");
        let mut m = f.model(rules, "event paid(a) = 2026-11-14 on 2026-11-14 attested by a\n", None);
        let owed = m.obligations();
        assert_eq!(owed.len(), 1);
        let (key, cell) = &owed[0];
        let w = m.winner(cell).unwrap();
        assert_eq!((key[3].to_string(), m.insts[w].due.as_ref().unwrap().to_string()),
                   ("2026-Q4".to_string(), "2027-01-31".to_string()));
        assert_eq!(winner_value(&mut m, "next", &[s("a")]).to_string(), "2027-Q1");
    })
}

#[test]
fn periods_written_and_typed() {
    deep(|| {
        let f = Files::new();
        let rules = "fact q(X, P: period)\n    attested by X\n";
        f.model(rules, concat!("event q(a, 2026-Q3) on 2026-07-01 attested by a\n",
                               "event q(a, 2026-11) on 2026-11-01 attested by a\n"), None);
        f.refused(rules, "event q(a, 2026-07-01) on 2026-07-01 attested by a\n",
                "P is a month, a quarter or a span of days");
        f.refuses("rule 1\n    p(2026-13)\n", "not a month");
    })
}

// ---------------------------------------------------------------- Projects
// `use` by name: one file, under the directory that holds bracton.toml.

const TOML: &str = "name = \"shop\"\ndescription = \"A corner shop\"\nbracton = \"0.1\"\n";
const LAW: &str = "public law \"the law\"\nfact worked(X)\n    attested by X\nrule 1\n    paid(X)\n    when\n        worked(X)\n";
const LEDGER: &str = "ledger l\nuse rules.law\nevent worked(a) on 2026-01-01 attested by a\n";

fn project(f: &Files, toml: Option<&str>, ledger: &str) -> PathBuf {
    if let Some(toml) = toml {
        f.write("bracton.toml", toml);
    }
    std::fs::create_dir_all(f.dir.join("rules")).unwrap();
    std::fs::create_dir_all(f.dir.join("books").join("2026")).unwrap();
    f.write("rules/law.brac", LAW);
    f.write("books/2026/ledger.brac", ledger)
}

fn load_at(path: &Path) -> Result<Program, LangError> {
    lang::load(path, None)
}

fn project_refused(saying: &str, toml: Option<&str>, ledger: &str) {
    let f = Files::new();
    match load_at(&project(&f, toml, ledger)) {
        Ok(_) => panic!("not refused, expected {:?}", saying),
        Err(e) => matches(&e, saying),
    }
}

#[test]
fn projects_a_name_is_a_file_under_the_root() {
    deep(|| {
        let f = Files::new();
        let program = load_at(&project(&f, Some(TOML), LEDGER)).unwrap();
        assert_eq!(program.sources.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["law", "l"]);
        assert_eq!(program.projects.values().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["shop"]);
    })
}

#[test]
fn projects_nothing_is_searched_for() {
    deep(|| {
        // law.brac is beside nothing that uses it by a shorter name: `use law` is the root's law.brac
        project_refused("no such file: law.brac, in the project shop", Some(TOML), &LEDGER.replace("rules.law", "law"));
    })
}

#[test]
fn projects_a_name_needs_a_project() {
    deep(|| project_refused("needs a project, and there is no bracton.toml", None, LEDGER))
}

#[test]
fn projects_a_path_in_quotes_needs_none() {
    deep(|| {
        let f = Files::new();
        let program = load_at(&project(&f, None, &LEDGER.replace("rules.law", "\"../../rules/law.brac\""))).unwrap();
        assert!(program.projects.is_empty());
    })
}

#[test]
fn projects_what_bracton_toml_must_say() {
    deep(|| {
        let colour = format!("{}colour = \"red\"\n", TOML);
        let spaced = TOML.replace("\"shop\"", "\"corner shop\"");
        let new = TOML.replace("\"0.1\"", "\"new\"");
        let later = TOML.replace("\"0.1\"", "\"99.0\"");
        for (toml, saying) in [
            ("", "name is required"),
            ("name = \"shop\"\nbracton = \"0.1\"\n", "description is required"),
            ("name = \"shop\"\ndescription = \"A shop\"\n", "bracton is required"),
            (colour.as_str(), "colour is not known here"),
            (spaced.as_str(), "name is a name"),
            (new.as_str(), "the version of the language"),
            (later.as_str(), "written in Bracton 99.0"),
            ("name = ", "bracton.toml: "),
        ] {
            project_refused(saying, Some(toml), LEDGER);
        }
    })
}

#[test]
fn projects_what_use_takes() {
    deep(|| {
        project_refused("use takes a name", Some(TOML), &LEDGER.replace("rules.law", "rules/law"));
        project_refused("use takes a name", Some(TOML), &LEDGER.replace("rules.law", "rules..law"));
    })
}

// ---------------------------------------------------------------- Together
// Terms over a year that rest on each other: a balance and what is used of it, each year.

const TOGETHER_RULES: &str = concat!(
    "fact earned(X, Year: number) = N\n    attested by X\nfact wanted(X, Year: number) = N\n    attested by X\n",
    "term balance(X, Year) = N over Year \"what is left at the end of the year\"\n",
    "term used(X, Year) = N over Year \"what is used in the year: what is wanted, up to what there is\"\n",
    "rule use\n    used(X, Y) = min(W, E + Last)\n    when\n        earned(X, Y) = E\n",
    "        wanted(X, Y) = W\n        Last = sum of balance(X, Y - 1)\n",
    "rule left\n    balance(X, Y) = Last + E - U\n    when\n        earned(X, Y) = E\n",
    "        used(X, Y) = U\n        Last = sum of balance(X, Y - 1)\n");
const TOGETHER_EVENTS: &str = concat!(
    "event earned(a, 2025) = 50 on 2025-12-31 attested by a\nevent wanted(a, 2025) = 20 on 2025-12-31 attested by a\n",
    "event earned(a, 2026) = 10 on 2026-12-31 attested by a\nevent wanted(a, 2026) = 70 on 2026-12-31 attested by a\n");

#[test]
fn together_each_year_in_turn() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(TOGETHER_RULES, TOGETHER_EVENTS, None);
        assert_eq!(table(&m, "balance", 1), map(&[("2025", "30"), ("2026", "0")]));
        assert_eq!(table(&m, "used", 1), map(&[("2025", "20"), ("2026", "40")]));
        for pred in ["balance", "used"] {
            verify_all(&mut m, pred);
        }
    })
}

#[test]
fn together_not_round_at_the_same_time() {
    deep(|| {
        let f = Files::new();
        let rules = TOGETHER_RULES.replace("        wanted(X, Y) = W\n        Last = sum of balance(X, Y - 1)\n",
                                           "        wanted(X, Y) = W\n        Last = sum of balance(X, Y)\n");
        let mut m = f.model(&rules, TOGETHER_EVENTS, None);
        assert_eq!(value(&mut m, "used", &[s("a"), int(2025)]), Holds::Undecided);
        let said: Vec<String> = issues(&mut m, "used", &[s("a"), int(2025)]).iter().map(|i| i.text.clone()).collect();
        assert!(said.join(" ").contains("only earlier values may be read"), "{:?}", said);
    })
}

#[test]
fn together_only_terms_over_a_time() {
    deep(|| {
        Files::new().refuses(&TOGETHER_RULES.replace(" = N over Year \"what is used", " = N \"what is used"), "circular definition");
    })
}

#[test]
fn together_the_time_first() {
    deep(|| {
        let rules = TOGETHER_RULES.replace("    when\n        earned(X, Y) = E\n        used(X, Y) = U\n",
                                           "    when\n        used(X, Y) = U\n        earned(X, Y) = E\n");
        Files::new().refuses(&rules, "reads used before it knows Y");
    })
}

// ---------------------------------------------------------------- Newer

#[test]
fn newer_a_term_worked_out_for_what_it_is_given() {
    deep(|| {
        // A rule whose premises leave its conclusion's arguments open is a function of them: worked
        // out for the arguments it is read with. It may be read as a premise or in an expression.
        let f = Files::new();
        let rules = concat!("fact index(Year: number) = N\n    attested by :bureau\n",
                            "fact paid(X, Year: number) = A\n    attested by X\n",
                            "term factor(Base: number, Year: number) = F \"the index for the year before, over the base year's\"\n",
                            "rule factor\n    factor(B, Y) = index(Y - 1) / index(B)\n",
                            "rule 1\n    adjusted(X, Y) = A * factor(2020, Y)\n    when\n        paid(X, Y) = A\n",
                            "rule 2\n    big(X, Y)\n    when\n        paid(X, Y) = A\n        factor(2020, Y) = F\n        A * F > $105\n");
        let mut m = f.model(rules, concat!("event index(2020) = 100 on 2021-01-01 attested by bureau\n",
                                           "event index(2023) = 110 on 2024-01-01 attested by bureau\n",
                                           "event paid(a, 2024) = $100 on 2024-12-31 attested by a\n",
                                           "event paid(a, 2030) = $100 on 2030-12-31 attested by a\n"), None);
        assert_eq!(shown(value(&mut m, "adjusted", &[s("a"), int(2024)])), "$110.00");
        assert!(truthy(&value(&mut m, "big", &[s("a"), int(2024)])));
        for pred in ["adjusted", "big"] {
            verify_winner(&mut m, pred, &[s("a"), int(2024)]);
        }
        assert_eq!(shown(value(&mut m, "factor", &[int(2020), int(2024)])), "11/10");
        // no index for 2029: no factor, so nothing adjusted
        assert_eq!(value(&mut m, "adjusted", &[s("a"), int(2030)]), Holds::Nothing);
        f.refuses(&rules.replace("factor(2020, Y) = F", "factor(_, Y) = F"), "read with all of them");
        f.refuses(&rules.replace("A * factor(2020, Y)", "A * factor(_, Y)"), "with all its arguments");
        // a rule that leaves its conclusion open, which nothing reads, is a mistake, as ever
        f.refuses(&format!("{}rule 3\n    loose(X)\n    when\n        paid(_, _) = _\n", rules), "X has no value in the conclusion");
    })
}

#[test]
fn newer_a_term_worked_out_for_many_is_found_for_each() {
    deep(|| {
        // Read for one party after another, a term worked out for its arguments finds each, though
        // its table had been indexed by party before the later ones were worked out.
        let f = Files::new();
        let rules = concat!("fact born(P: party) = D: date\n    attested by P\n",
                            "fact year_of(P: party, Year: number)\n    attested by P\n",
                            "term year_end(P: party, Year: number) = D: date \"the last day of the year\"\n",
                            "fact closes_early(P: party, Year: number)\n    attested by P\n",
                            "rule year_end\n    year_end(P, Y) = day(Y, 12, 31)\n    when\n        not closes_early(P, Y)\n",
                            "rule old\n    old(P, Y)\n    when\n        year_of(P, Y)\n        born(P) = B\n        year_end(P, Y) = E\n",
                            "        add_months(B, 780) <= E\n");
        let people: Vec<String> = (0..12).map(|i| format!("p{}", i)).collect();
        let events: String = people.iter().map(|p| format!("event born({p}) = 1950-01-01 on 2025-01-01 attested by {p}\n\
                                                            event year_of({p}, 2024) on 2025-01-01 attested by {p}\n")).collect();
        let mut m = f.model(rules, &events, None);
        let old: Vec<String> = people.iter().filter(|p| truthy(&value(&mut m, "old", &[s(p), int(2024)]))).cloned().collect();
        assert_eq!(old, people);
    })
}

#[test]
fn newer_conditions() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact a(X) = N: number\n    attested by X\nfact b(X) = N: number\n    attested by X\n",
                            "fact spent(X, Y: number) = A\n    attested by X\n",
                            "rule 1\n    either(X)\n    when\n        a(X) = A\n        b(X) = B\n        A > 5 and B > 5 or (A < 0 or B < 0) and A != B\n",
                            "rule 2\n    n(X) = count of spent(X, Y) = S where S > $0 and (Y < 2000 or Y > 2020)\n    when\n        a(X) = _\n",
                            "rule 3\n    none(X)\n    when\n        a(X) = _\n        not spent(X, Y) = S where S > $100 or Y = 1999\n");
        let mut m = f.model(rules, concat!("event a(p) = 6 on 2026-01-01 attested by p\nevent b(p) = 7 on 2026-01-01 attested by p\n",
                                           "event a(q) = -1 on 2026-01-01 attested by q\nevent b(q) = 3 on 2026-01-01 attested by q\n",
                                           "event a(r) = 6 on 2026-01-01 attested by r\nevent b(r) = 3 on 2026-01-01 attested by r\n",
                                           "event spent(p, 1999) = $5 on 2026-01-01 attested by p\nevent spent(p, 2010) = $5 on 2026-01-01 attested by p\n",
                                           "event spent(p, 2021) = $5 on 2026-01-01 attested by p\nevent spent(q, 2010) = $5 on 2026-01-01 attested by q\n"), None);
        let either: Vec<bool> = ["p", "q", "r"].iter().map(|x| truthy(&value(&mut m, "either", &[s(x)]))).collect();
        assert_eq!(either, [true, true, false]);
        assert_eq!(value(&mut m, "n", &[s("p")]), Holds::Value(int(2)));
        let none: Vec<bool> = ["p", "q"].iter().map(|x| truthy(&value(&mut m, "none", &[s(x)]))).collect();
        assert_eq!(none, [false, true]);
        for x in ["p", "q"] {
            verify_winner(&mut m, "either", &[s(x)]);
        }
    })
}

#[test]
fn newer_expect_undecided() {
    deep(|| {
        let f = Files::new();
        f.write("rules.brac", concat!("public law\nfact paid(X) = A\n    attested by X\n",
                                      "rule 1 \"the rate for 2020 is not encoded\"\n    tax(X) = unencoded\n    when\n        paid(X) = _\n"));
        let case = f.write("case.brac", concat!("case c \"c\"\nuse \"rules.brac\"\n",
                                                "event paid(a) = $5 on 2026-01-01 attested by a\n",
                                                "expect undecided tax(a) because \"rate for 2020\"\n"));
        assert!(unmet(&mut model_of(&case)).is_empty());
        let text = std::fs::read_to_string(&case).unwrap().replace("\"rate for 2020\"", "\"rate for 2021\"");
        std::fs::write(&case, text).unwrap();
        assert!(unmet(&mut model_of(&case))[0].1.contains("not on"));
    })
}

#[test]
fn newer_an_aggregate_that_tests_its_value() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact spent(X, Year: number) = A\n    attested by X\n",
                            "rule 1\n    years(X) = N\n    when\n        spent(X, _) = _\n",
                            "        N = count of spent(X, Y) = A where A > $0 and Y > 2020\n");
        let mut m = f.model(rules, concat!("event spent(a, 2020) = $5 on 2026-01-01 attested by a\n",
                                           "event spent(a, 2021) = $0 on 2026-01-01 attested by a\n",
                                           "event spent(a, 2022) = $7 on 2026-01-01 attested by a\n"), None);
        assert_eq!(value(&mut m, "years", &[s("a")]), Holds::Value(int(1)));
        verify_winner(&mut m, "years", &[s("a")]);
    })
}

#[test]
fn newer_a_fraction_in_a_table_and_cites_among_rows() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("table parts\n    part(N) = F\n    cites 1(a) \"a sixth\"\n    row 1 1/6\n    row 2 1/6\n",
                            "    cites 1(b) \"a third\"\n    row 3 1/3\n");
        f.write("rules.brac", &format!("public law\n{}", rules));
        let program = load_at(&f.dir.join("rules.brac")).unwrap();
        let got: BTreeMap<String, (String, Vec<String>)> = program.rules.iter().map(|r| {
            let head = r.head.as_ref().unwrap();
            (head.args[0].lit_value().unwrap().to_string(),
             (head.value.lit_value().unwrap().to_string(), r.cites.iter().map(|c| c.place.clone()).collect()))
        }).collect();
        let want = |v: &str, c: &str| (v.to_string(), vec![c.to_string()]);
        assert_eq!(got, BTreeMap::from([("1".to_string(), want("1/6", "1(a)")), ("2".to_string(), want("1/6", "1(a)")),
                                        ("3".to_string(), want("1/3", "1(b)"))]));
    })
}

#[test]
fn newer_no_arguments() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact year_found() = Year: number\n    attested by :secretary\n",
                            "fact built(X) = Year: number\n    attested by X\n",
                            "rule 1\n    late(X)\n    when\n        built(X) = B\n        year_found() = F\n        B > F\n");
        let mut m = f.model(rules, concat!("event year_found() = 2033 on 2034-01-01 attested by secretary\n",
                                           "event built(a) = 2035 on 2035-01-01 attested by a\n"), None);
        assert!(truthy(&value(&mut m, "late", &[s("a")])));
    })
}

#[test]
fn newer_or() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact first(X) = Year: number\n    attested by X\nfact years(X) = N: number\n    attested by X\n",
                            "rule 1\n    startup(X)\n    when\n        first(X) = F\n        years(X) = N\n        F > 1983 or N < 3\n");
        let mut m = f.model(rules, concat!("event first(a) = 1980 on 2026-01-01 attested by a\nevent years(a) = 2 on 2026-01-01 attested by a\n",
                                           "event first(b) = 1980 on 2026-01-01 attested by b\nevent years(b) = 4 on 2026-01-01 attested by b\n"), None);
        assert!(truthy(&value(&mut m, "startup", &[s("a")])));
        assert_eq!(value(&mut m, "startup", &[s("b")]), Holds::Nothing);
        verify_winner(&mut m, "startup", &[s("a")]);
        f.refuses(&rules.replace("F > 1983 or N < 3", "F > 1983 or Z < 3"), "Z has no value");
    })
}

#[test]
fn newer_words_of_the_language_as_symbols_where_nothing_is_a_variable() {
    deep(|| {
        let f = Files::new();
        let rules = "fact kind(X) = K\n    attested by X\nrule 1\n    units(X)\n    when\n        kind(X) = :unit\n";
        let mut m = f.model(rules, "event kind(unit) = unit on 2026-01-01 attested by unit\n", None);
        assert!(truthy(&value(&mut m, "units", &[s("unit")])));
    })
}

#[test]
fn newer_spans() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact fiscal(X) = P: period\n    attested by X\n",
                            "rule 1\n    after(X) = overlap(P, span(2018-01-01, end(P)))\n    when\n        fiscal(X) = P\n",
                            "rule 2\n    length(X) = days(P)\n    when\n        fiscal(X) = P\n",
                            "rule 3\n    in_2018(X) = overlap(P, calendar_year(2018))\n    when\n        fiscal(X) = P\n");
        let mut m = f.model(rules, "event fiscal(a) = 2017-07-01..2018-06-30 on 2018-07-01 attested by a\n", None);
        let got = (value(&mut m, "after", &[s("a")]), value(&mut m, "length", &[s("a")]), value(&mut m, "in_2018", &[s("a")]));
        assert_eq!(got, (Holds::Value(int(181)), Holds::Value(int(365)), Holds::Value(int(181))));
        f.refuses(&format!("{}rule 4\n    bad(X)\n    when\n        fiscal(X) = P\n        P = 2018-07-01..2018-06-30\n", rules),
                  "cannot end");
    })
}

// ---------------------------------------------------------------- Stubs

const STUB_RULES: &str = concat!(
    "stub taxable_income(X, Year: number) = A \"taxable income (section 63), not encoded\"\n",
    "rule 1\n    tax(X, Y) = I * 10%\n    when\n        taxable_income(X, Y) = I\n");

#[test]
fn stubs_assumed() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(STUB_RULES, "assume taxable_income(a, 2018) = $50,000 because \"the return says so\"\n", None);
        assert_eq!(shown(value(&mut m, "tax", &[s("a"), int(2018)])), "$5,000.00");
        verify_winner(&mut m, "tax", &[s("a"), int(2018)]);
        let w = winner(&mut m, "tax", &[s("a"), int(2018)]);
        let lines: Vec<String> = render_with_rules(&mut m, Of::Inst(w)).into_iter().map(|(line, _)| line).collect();
        assert!(lines.iter().any(|l| l.contains("assumed: its law is not encoded, because the return says so")), "{:?}", lines);
        // nothing assumed: there is none
        assert_eq!(value(&mut f.model(STUB_RULES, "", None), "tax", &[s("a"), int(2018)]), Holds::Nothing);
    })
}

#[test]
fn stubs_refused() {
    deep(|| {
        let f = Files::new();
        f.refuses(&format!("{}rule 2\n    taxable_income(X, Y) = $1\n    when\n        tax(X, Y) = _\n", STUB_RULES), "is a stub");
        f.refused("fact income(X) = A\n    attested by X\n", "assume income(a) = $5\n", "only a stub may be assumed");
        f.refused(&format!("{}assume taxable_income(a, 2018) = $5\n", STUB_RULES), "", "cannot hold a assume");
    })
}

#[test]
fn facts_that_stand_in_for_law_not_encoded() {
    deep(|| {
        let f = Files::new();
        let rules = concat!(
            "fact net_loss(X, Year: number) = A \"net short-term capital loss (section 1222(6))\"\n",
            "    attested by X\n    defined in 1222(6)\n",
            "fact paid(X, Year: number) = A \"what was paid\"\n    defined in 61(a)\n    attested by X\n",
            "fact born(X) = D: date\n    attested by X\n");
        let program = f.program(rules, "").unwrap();
        let place = |p: &str| program.facts.iter().find(|(n, _)| &***n == p).unwrap().1.defined_in.clone();
        assert_eq!((place("net_loss"), place("paid"), place("born")), ("1222(6)".into(), "61(a)".into(), String::new()));
        // it is still a fact, attested as any other
        let mut m = f.model(rules, "event net_loss(a, 2024) = $5 on 2024-12-31 attested by a\n", None);
        assert_eq!(shown(value(&mut m, "net_loss", &[s("a"), int(2024)])), "$5.00");
        f.refuses("fact loss(X) = A\n    attested by X\n    defined 1222(6)\n", "defined in");
        f.refuses("fact loss(X) = A\n    attested by X\n    defined in\n", "defined in");
    })
}

// ---------------------------------------------------------------- Contradictions
// Premises the law says cannot all be so: each is undecided, and so is all that rests on it.

const KINDS: &str = concat!(
    "types T: party, Y: number, A: USD\n",
    "fact individual(T) \"an individual\"\n    attested by T\n",
    "fact trust_deed(T) \"a deed of trust\"\n    attested by T\n",
    "fact estate(T) \"an estate\"\n    attested by T\n",
    "fact member(T) \"a member of a business\"\n    attested by T\n",
    "fact income(T, Y) = A \"income\"\n    attested by T\n",
    "judgment conserving(T) \"Does {T} hold property to conserve it?\"\n",
    "    answered by T\n    open to :secretary\n    settled by :court\n",
    "rule trust \"a trust: a deed, to conserve property\"\n    trust(T)\n    when\n",
    "        trust_deed(T)\n        judged conserving(T)\n",
    "exclusive kinds \"an individual, a trust or an estate, and not two of them\"\n",
    "    individual(T)\n    trust(T)\n    estate(T)\n",
    "rule tax \"a tax on an individual\"\n    tax(T, Y) = A * 10%\n    when\n",
    "        individual(T)\n        income(T, Y) = A\n",
    "rule other \"a tax on the rest\"\n    other_tax(T, Y) = A * 20%\n    when\n",
    "        income(T, Y) = A\n        not individual(T)\n");

fn kinds_events(who: &str, facts: &[&str]) -> String {
    let mut out: String = facts.iter().map(|f| format!("event {f}({who}) on 2026-01-01 attested by {who}\n")).collect();
    out += &format!("event income({who}, 2025) = $100 on 2026-01-01 attested by {who}\n");
    out
}

const YES: &str = "answer conserving(ana) is yes on 2026-01-02 by ana for ana because \"x\"\n";
const NO: &str = "answer conserving(ana) is no on 2026-01-02 by ana for ana because \"x\"\n";

/// What a cell's issues say, each in turn.
fn said(m: &mut Model, pred: &str, args: &[Value]) -> String {
    let mut texts: Vec<String> = issues(m, pred, args).iter().map(|i| i.text.clone()).collect();
    texts.sort();
    texts.join(" ")
}

#[test]
fn contradictions_both_so() {
    deep(|| {
        let f = Files::new();
        let mut m = f.model(KINDS, &(kinds_events("ana", &["individual", "trust_deed"]) + YES + &kinds_events("bo", &["individual"])), None);
        for (pred, args) in [("individual", vec![s("ana")]), ("trust", vec![s("ana")]),
                             ("tax", vec![s("ana"), int(2025)]), ("other_tax", vec![s("ana"), int(2025)])] {
            assert_eq!(value(&mut m, pred, &args), Holds::Undecided, "{}", pred);
            let said = said(&mut m, pred, &args);
            assert!(said.contains("individual(ana) and trust(ana) cannot both be so (law/kinds"), "{}", said);
        }
        let tax: Vec<&str> = issues(&mut m, "tax", &[s("ana"), int(2025)]).iter().map(|i| i.kind).collect();
        assert_eq!(tax, ["inconsistent"]);
        // one who is only an individual is not touched
        assert_eq!(shown(value(&mut m, "tax", &[s("bo"), int(2025)])), "$10.00");
        assert_eq!(value(&mut m, "other_tax", &[s("bo"), int(2025)]), Holds::Nothing);
        verify_winner(&mut m, "tax", &[s("bo"), int(2025)]);
        assert_eq!(m.violations.len(), 1);
        let v = m.violations[0].clone();
        assert!(v.certain());
        let lines = render(&mut m, Of::Violation(&v));
        assert_eq!(lines[0], "contradiction law/kinds");
        assert!(lines.iter().any(|l| l == "  individual(ana)    [attested by ana, 2026-01-01]"), "{:?}", lines);
        assert!(lines.iter().any(|l| l.contains("conserving(ana)?  yes: judged by ana")), "{:?}", lines);
    })
}

#[test]
fn contradictions_as_what_is_open_goes() {
    deep(|| {
        // Whatever is called decided comes out the same however the open questions go.
        let f = Files::new();
        let events = kinds_events("ana", &["individual", "trust_deed"]);
        let mut m = f.model(KINDS, &events, None);
        assert_eq!(value(&mut m, "tax", &[s("ana"), int(2025)]), Holds::Undecided);
        let said = said(&mut m, "tax", &[s("ana"), int(2025)]);
        assert!(said.contains("Does ana hold property to conserve it?"), "{}", said);
        assert!(said.contains("individual(ana) and trust(ana) may both be so, which cannot be"), "{}", said);
        assert!(!m.violations[0].certain());
        assert_eq!(shown(value(&mut f.model(KINDS, &(events.clone() + NO), None), "tax", &[s("ana"), int(2025)])), "$10.00");
        assert_eq!(value(&mut f.model(KINDS, &(events + YES), None), "tax", &[s("ana"), int(2025)]), Holds::Undecided);
    })
}

#[test]
fn contradictions_round_after_round() {
    deep(|| {
        // What a contradiction leaves undecided may bring another within reach.
        let f = Files::new();
        let rules = format!("{}{}", KINDS, concat!(
            "rule nonperson \"a trust that is not an individual\"\n    nonperson(T)\n    when\n",
            "        trust(T)\n        not individual(T)\n",
            "contradiction no-members \"what is not a person has no members\"\n    when\n",
            "        nonperson(T)\n        member(T)\n"));
        let mut m = f.model(&rules, &(kinds_events("ana", &["individual", "trust_deed", "member"]) + YES), None);
        assert_eq!(value(&mut m, "member", &[s("ana")]), Holds::Undecided);
        let said = said(&mut m, "member", &[s("ana")]);
        assert!(said.contains("nonperson(ana) and member(ana) may both be so"), "{}", said);
        assert_eq!(m.violations.len(), 2);
    })
}

#[test]
fn contradictions_conditions() {
    deep(|| {
        let f = Files::new();
        let rules = concat!("fact spouse(T: party, P: party) \"a spouse\"\n    attested by T\n",
                            "fact age(T: party) = N: number \"age in years\"\n    attested by T\n",
                            "contradiction spouses \"no more than one spouse at once\"\n    when\n",
                            "        spouse(T, _)\n        N = count of spouse(T, _)\n        N > 1\n",
                            "contradiction age \"an age is not less than nothing\"\n    when\n",
                            "        age(_) = N\n        N < 0\n");
        let events: String = ["bo", "cy"].iter().map(|p| format!("event spouse(ana, {p}) on 2026-01-01 attested by ana\n")).collect::<String>()
            + "event spouse(dee, bo) on 2026-01-01 attested by dee\n"
            + "event age(ana) = -1 on 2026-01-01 attested by ana\n"
            + "event age(dee) = 30 on 2026-01-01 attested by dee\n";
        let mut m = f.model(rules, &events, None);
        assert_eq!(value(&mut m, "spouse", &[s("ana"), s("bo")]), Holds::Undecided);
        assert_eq!(value(&mut m, "spouse", &[s("ana"), s("cy")]), Holds::Undecided);
        assert!(matches!(value(&mut m, "spouse", &[s("dee"), s("bo")]), Holds::Value(Value::Bool(true))));
        let said = said(&mut m, "age", &[s("ana")]);
        assert!(said.contains("age(ana) = -1 cannot be so (law/age"), "{}", said);
        assert_eq!(shown(value(&mut m, "age", &[s("dee")])), "30");
    })
}

#[test]
fn contradictions_not_asked() {
    deep(|| {
        // An individual is not asked whether it is also an estate.
        let f = Files::new();
        let rules = format!("{}rule estate-tax \"a tax on an estate\"\n    estate_tax(T)\n    when\n        estate(T)\n", KINDS);
        let asked = |events: &str| -> Vec<String> {
            let mut m = f.model(&rules, events, None);
            Interview::new(&mut m, vec![]).questions("estate_tax", &[Some(s("ana"))]).iter().map(|q| q.pred.to_string()).collect()
        };
        assert_eq!(asked(""), ["estate"]);
        assert!(asked(&kinds_events("ana", &["individual"])).is_empty());
        // where the other premise is still open, the question stands
        assert_eq!(asked(&kinds_events("ana", &["trust_deed"])), ["estate"]);
    })
}

#[test]
fn contradictions_refused() {
    deep(|| {
        let f = Files::new();
        let with = |more: &str| format!("{}{}", KINDS, more);
        f.refuses(&with("contradiction c\n    when\n        individual(T)\n        not estate(T)\n"),
                  "contradiction c rests on what is not so");
        f.refuses(&with("exclusive e\n    individual(T)\n"), "fewer than two");
        f.refuses(&with("exclusive e\n    individual(T)\n    corporation(T)\n"), "nothing declares or concludes corporation");
        f.refuses(&with("exclusive e\n    individual(T)\n    income(T)\n"), "income takes 2 argument");
        f.refuses(&with("exclusive e\n    individual(T)\n    income(P, _) = _\n"), "written only once");
        f.refuses(&with("contradiction c\n    individual(T)\n"), "`when` goes on a line of its own");
        f.refuses(&with("contradiction c\n    when\n        1 > 0\n"), "reads nothing");
        f.refused(KINDS, "contradiction c\n    when\n        individual(ana)\n", "cannot hold a contradiction");
    })
}

// ---------------------------------------------------------------- EventsFromCsv
// `events NAME from "file.csv"`: an event for each row, the columns named as the fact's
// declaration names its arguments and value, each cell read as the declaration types it.

const CSV_RULES: &str = concat!(
    "types Shop: party, Day: date, Paid: USD\n",
    "fact paid(Shop, Day) = Paid \"what the shop paid that day\"\n    attested by Shop or :bank\n",
    "fact opened(Shop, Day) \"the shop opened that day\"\n    attested by Shop\n",
    "fact note(Shop) = Words: text \"what the shop says of itself\"\n    attested by Shop\n",
    "rule total \"all it paid\"\n    total(Shop) = T\n    when\n",
    "        paid(Shop, _) = _\n        T = sum of paid(Shop, _)\n");

fn run_with(f: &Files, block: &str, csv: &str) -> Model {
    f.write("rows.csv", csv);
    f.model(CSV_RULES, block, None)
}

fn run_refused(f: &Files, block: &str, csv: &str, saying: &str) {
    f.write("rows.csv", csv);
    f.refused(CSV_RULES, block, saying);
}

#[test]
fn csv_rows_are_events() {
    deep(|| {
        let f = Files::new();
        let mut m = run_with(&f, "events paid from \"rows.csv\"\n    attested by bank via \"statement\"\n",
                             "Shop,Day,Paid,on\nana,2026-01-02,12.50,2026-01-03\nana,2026-01-05,$7.50,2026-01-06\n");
        assert_eq!(value(&mut m, "total", &[s("ana")]), Holds::Value(usd("20")));
        let e = &m.program.events[0];
        assert_eq!((e.on, e.where_.as_str()), (Some(date(2026, 1, 3)), "rows.csv:2"));
        assert_eq!(e.attested, [(s("bank"), "statement".to_string())]);
    })
}

#[test]
fn csv_columns_in_any_order_with_one_day() {
    deep(|| {
        let f = Files::new();
        let mut m = run_with(&f, "events paid from \"rows.csv\" on 2026-02-01\n    attested by bank\n",
                             "Paid,Day,Shop\n3,2026-01-02,ana\n\n4,2026-01-03,ana\n");
        assert_eq!(value(&mut m, "total", &[s("ana")]), Holds::Value(usd("7")));
        let days: BTreeSet<_> = m.program.events.iter().map(|e| e.on).collect();
        assert_eq!(days, BTreeSet::from([Some(date(2026, 2, 1))]));
    })
}

#[test]
fn csv_day_from_a_column() {
    deep(|| {
        let f = Files::new();
        let m = run_with(&f, "events paid from \"rows.csv\" on Day\n    attested by bank\n", "Shop,Day,Paid\nana,2026-01-02,3\n");
        assert_eq!(m.program.events[0].on, Some(date(2026, 1, 2)));
    })
}

#[test]
fn csv_no_value_and_text() {
    deep(|| {
        let f = Files::new();
        f.write("notes.csv", "Shop,Words\nana,\"open late, mostly\"\n");
        let mut m = run_with(&f, concat!("events opened from \"rows.csv\" on 2026-02-01\n    attested by ana\n",
                                         "events note from \"notes.csv\" on 2026-02-01\n    attested by ana\n"),
                             "Shop,Day\nana,2026-01-02\n");
        assert!(truthy(&value(&mut m, "opened", &[s("ana"), day(2026, 1, 2)])));
        assert_eq!(value(&mut m, "note", &[s("ana")]), Holds::Value(Value::text("open late, mostly")));
    })
}

#[test]
fn csv_refused() {
    deep(|| {
        let f = Files::new();
        let one_day = "events paid from \"rows.csv\" on 2026-02-01\n    attested by bank\n";
        for (block, csv, saying) in [
            ("events paid from \"rows.csv\"\n    attested by bank\n", "Shop,Day,Paid\nana,2026-01-02,3\n",
             r"rows.csv:1: the columns for paid are Shop, Day, Paid, on; missing on"),
            ("events paid from \"rows.csv\"\n    attested by bank\n", "Shop,Day,Paid,on,Till\n",
             r"not one of them: Till"),
            (one_day, "Shop,Day,Paid\nana,2026-01-02\n", r"rows.csv:2: 2 cells, and 3 columns"),
            (one_day, "Shop,Day,Paid\nana,,3\n", r"rows.csv:2: an empty cell"),
            (one_day, "Shop,Day,Paid\nana,2026-01-02,3 hours\n", r"rows.csv:2"),
            (one_day, "Shop,Day,Paid\nana,soon,3\n", r"rows.csv:2: paid: Day is a date"),
            ("events paid from \"rows.csv\" on Till\n    attested by bank\n", "Shop,Day,Paid\n",
             r"Till is not a column for paid"),
            ("events owed from \"rows.csv\"\n    attested by bank\n", "Shop\n",
             r"owed is not a fact declared in a file this one uses"),
            ("events paid from \"missing.csv\"\n    attested by bank\n", "", r"no such file"),
        ] {
            run_refused(&f, block, csv, saying);
        }
    })
}

#[test]
fn csv_not_in_law() {
    deep(|| Files::new().refuses("events paid from \"rows.csv\"\n    attested by bank\n", "cannot hold a events"))
}
