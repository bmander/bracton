//! Names: variables and :symbols, in any script, and the names that may deceive.

mod common;

use bracton::engine::Model;
use common::*;
use std::collections::BTreeMap;

const RENT: &str = "
fact 家賃(貸主, 借主, 月) = 金額
    attested by 貸主 or 借主
rule 1 \"月の家賃は翌月5日までに支払う\"
    owes(借主, 貸主, :家賃, 月) = 金額  due next_month(月, 5)
    when
        家賃(貸主, 借主, 月) = 金額
";

/// What is owed, each key and amount written out, and the model it is owed in.
fn owed(f: &Files, rules: &str, events: &str) -> (BTreeMap<Vec<String>, String>, Model) {
    let m = f.model(rules, events, None);
    let mut out = BTreeMap::new();
    for (k, c) in m.obligations() {
        let w = m.winner(&c).unwrap();
        out.insert(k.iter().map(|v| v.to_string()).collect(), m.insts[w].value.as_ref().unwrap().to_string());
    }
    (out, m)
}

fn one(key: &[&str], value: &str) -> BTreeMap<Vec<String>, String> {
    BTreeMap::from([(key.iter().map(|s| s.to_string()).collect(), value.to_string())])
}

/// The keys of a predicate's cells.
fn keys(m: &Model, pred: &str) -> Vec<Vec<bracton::values::Value>> {
    m.cells(pred).map(|t| t.keys().map(|k| k.to_vec()).collect()).unwrap_or_default()
}

fn warnings(m: &Model) -> Vec<String> {
    m.warnings.iter().map(|w| w.to_string()).collect()
}

// ---- Names

#[test]
fn japanese() {
    deep(|| {
        let f = Files::new();
        let (owed, _) = owed(&f, RENT, "event 家賃(山田, 佐藤, 2026-04-01) = $800 on 2026-04-01 attested by 山田\n");
        assert_eq!(owed, one(&["佐藤", "山田", "家賃", "2026-04-01"], "$800.00"));
    })
}

#[test]
fn names_with_combining_marks() {
    deep(|| {
        // Devanagari vowel signs are marks, not letters: they must not split a name.
        let f = Files::new();
        let rules = "fact किराया(मालिक, किरायेदार) = राशि\n    attested by मालिक\n\
                     rule 1\n    owes(किरायेदार, मालिक, :किराया, 2026-01-01) = राशि  due 2026-01-05\n\
                     \x20   when\n        किराया(मालिक, किरायेदार) = राशि\n";
        let (owed, _) = owed(&f, rules, "event किराया(राम, श्याम) = $5 on 2026-01-01 attested by राम\n");
        assert_eq!(owed, one(&["श्याम", "राम", "किराया", "2026-01-01"], "$5.00"));
    })
}

#[test]
fn case_means_nothing() {
    deep(|| {
        // Lower-case variables, a capitalised symbol.
        let f = Files::new();
        let rules = "fact rent(landlord, tenant) = amount\n    attested by landlord\n\
                     rule 1\n    owes(tenant, landlord, :Rent, 2026-01-01) = amount  due 2026-01-05\n\
                     \x20   when\n        rent(landlord, tenant) = amount\n";
        let (owed, _) = owed(&f, rules, "event rent(Ana, bo) = $5 on 2026-01-01 attested by Ana\n");
        assert_eq!(owed, one(&["bo", "Ana", "Rent", "2026-01-01"], "$5.00"));
    })
}

#[test]
fn one_name_however_typed() {
    deep(|| {
        let f = Files::new();
        let (composed, decomposed) = ("caf\u{e9}", "cafe\u{301}");
        let rules = format!("fact sold(Shop, Item) = Price\n    attested by Shop\n\
                             rule 1\n    owes(:{composed}, Shop, :sale, 2026-01-01) = Price  due 2026-01-05\n\
                             \x20   when\n        sold(Shop, Item) = Price\n        Item = :{composed}\n");
        let (owed, m) = owed(&f, &rules, &format!("event sold(s, {decomposed}) = $3 on 2026-01-01 attested by s\n"));
        assert_eq!(owed, one(&[composed, "s", "sale", "2026-01-01"], "$3.00"));
        assert!(m.warnings.is_empty(), "{:?}", warnings(&m));
    })
}

#[test]
fn a_symbol_in_a_ledger_may_have_its_colon() {
    deep(|| {
        let f = Files::new();
        let (owed, _) = owed(&f, RENT, "event 家賃(:山田, 佐藤, 2026-04-01) = $800 on 2026-04-01 attested by :山田\n");
        assert_eq!(owed.len(), 1);
    })
}

#[test]
fn a_bare_name_in_a_rule_is_a_variable() {
    deep(|| {
        let f = Files::new();
        let m = f.model("fact f(X) = V\n    attested by X\n\
                         rule 1\n    p(X, kind) = V\n    when\n        f(X) = V\n        g(kind)\n\
                         rule 2\n    g(:wages)\n",
                        "event f(a) = 1 on 2026-01-01 attested by a\n", None);
        assert_eq!(keys(&m, "p"), [sym(&["a", "wages"])]);
    })
}

// ---- Refused

#[test]
fn refused_a_word_of_the_language() {
    deep(|| {
        Files::new().refuses("fact f(X) = V\n    attested by X\nrule 1\n    p(X, for) = V\n    when\n        f(X) = V\n",
                             "for is a word of the language; for the symbol, write :for");
    })
}

#[test]
fn refused_the_symbol_of_a_word_of_the_language() {
    deep(|| {
        let f = Files::new();
        let m = f.model("fact f(X) = V\n    attested by X\nrule 1\n    p(X, :for) = V\n    when\n        f(X) = V\n",
                        "event f(a) = 1 on 2026-01-01 attested by a\n", None);
        assert_eq!(keys(&m, "p"), [sym(&["a", "for"])]);
    })
}

#[test]
fn refused_a_variable_written_once() {
    deep(|| {
        let f = Files::new();
        f.refuses("fact f(X) = V\n    attested by X\nrule 1\n    p(X) = 1\n    when\n        f(X) = V\n",
                  "in law/1, V is written only once");
        // a forgotten colon is caught the same way
        f.refuses("fact f(X, K) = V\n    attested by X\nrule 1\n    p(X) = V\n    when\n        f(X, wages) = V\n",
                  "wages is written only once");
        f.model("fact f(X) = V\n    attested by X\nrule 1\n    p(X) = 1\n    when\n        f(X) = _v\n", "", None);
    })
}

#[test]
fn refused_reordering_characters() {
    deep(|| {
        Files::new().refuses("fact f(X) = V \"a gloss \u{202e} reversed\"\n    attested by X\n", "U\\+202E");
    })
}

#[test]
fn refused_invisible_characters_outside_quotes() {
    deep(|| {
        let f = Files::new();
        f.refuses("fact f(X\u{200f}) = V\n    attested by X\n", "U\\+200F RIGHT-TO-LEFT MARK");
        f.model("fact f(X) = V \"שכר \u{200f}$5\"\n    attested by X\n", "", None);
    })
}

// ---- Deceptive

const PAID: &str = "fact paid(From, To) = Amount\n    attested by From\n";

fn deceptive(events: &str) -> Vec<String> {
    warnings(&Files::new().model(PAID, events, None))
}

#[test]
fn deceptive_a_cyrillic_letter_in_a_latin_name() {
    deep(|| {
        let warnings = deceptive("event paid(acme, ana) = $1 on 2026-01-01 attested by acme\n\
                                  event paid(\u{430}cme, ana) = $1 on 2026-01-01 attested by \u{430}cme\n");
        assert_eq!(warnings.len(), 2, "{:?}", warnings);
        assert!(warnings[0].contains("mixes scripts (Cyrillic, Latin)"), "{:?}", warnings);
        assert!(warnings[1].contains("looks like acme"), "{:?}", warnings);
        assert!(warnings[1].contains("CYRILLIC SMALL LETTER A"), "{:?}", warnings);
    })
}

#[test]
fn deceptive_a_whole_name_in_another_script() {
    deep(|| {
        // Every letter Cyrillic: one script, but the same look as a Latin name in the program.
        let warnings = deceptive("event paid(pop, ana) = $1 on 2026-01-01 attested by pop\n\
                                  event paid(\u{440}\u{43e}\u{440}, ana) = $1 on 2026-01-01 \
                                  attested by \u{440}\u{43e}\u{440}\n");
        assert_eq!(warnings.len(), 1, "{:?}", warnings);
        assert!(warnings[0].contains("looks like pop"), "{:?}", warnings);
    })
}

#[test]
fn deceptive_scripts_written_together() {
    deep(|| {
        // Japanese mixes Han, Hiragana and Katakana, and often Latin.
        assert!(deceptive("event paid(東京ガス, お客さまA) = $1 on 2026-01-01 attested by 東京ガス\n").is_empty());
    })
}

#[test]
fn deceptive_names_unlike_each_other() {
    deep(|| {
        assert!(deceptive("event paid(ana, 安娜) = $1 on 2026-01-01 attested by ana\n").is_empty());
    })
}
