//! Each rule linked to the published text it encodes.

mod common;
mod support;

use bracton::lang::{self, Cited, Expr, Program};
use bracton::proof::{render_with_rules, Of};
use bracton::serve;
use common::*;
use support::brac_files;
use std::collections::BTreeMap;

const PROJECT: &str = "name = \"law\"\ndescription = \"Some law\"\nbracton = \"0.1\"\n";

const USC29: &str = r#"name = "Title 29, United States Code"
system = "usc"
default = "2024"

[editions.2024]
title = "United States Code, 2024 edition"
link = "https://www.law.cornell.edu/uscode/text/29/{section}#{path|_}"
"#;

const CFR29: &str = r#"name = "Title 29, Code of Federal Regulations"
system = "cfr"
default = "current"

[editions.current]
title = "Electronic Code of Federal Regulations"
link = "https://www.ecfr.gov/current/title-29/section-{section}#p-{section}{path}"
"#;

const LAW: &str = r#"document USC29
document CFR29
fact f(X) = V
    attested by X
rule 207(a)(1)
    p(X) = V
    when
        f(X) = V
rule 778.113(b)-weekly
    q(X) = V
    when
        f(X) = V
rule unlinked
    r(X) = V
    when
        f(X) = V
rule own
    source "https://example.org/the-text"
    s(X) = V
    when
        f(X) = V
"#;

const CITES: &str = r#"rule 207(a)(2)
    cites "one and  one-half times"
    cites 207(e) "regular rate"
    cites 207(a)(1)
    t(X) = V
    when
        f(X) = V
table kinds "what is left out of the regular rate"
    cites 207(e) "shall not be deemed"
    left_out(Kind)
    row bonus   cites 207(e)(1)      # at the employer's discretion
    row gift    cites 207(e)(2) "sums paid as gifts" cites 207(e)(3)
    row other
"#;

/// A rule's label, without its ruleset.
fn own(label: &str) -> &str {
    label.split_once('/').unwrap().1
}

/// A project whose documents are title 29 of the Code and of the regulations.
fn project() -> Files {
    let files = Files::new();
    files.write("bracton.toml", PROJECT);
    files.write("documents/USC29.toml", USC29);
    files.write("documents/CFR29.toml", CFR29);
    files
}

fn program(files: &Files, rules: &str) -> std::rc::Rc<Program> {
    files.program(rules, "").unwrap_or_else(|e| panic!("{}", e))
}

fn urls(rules: &str) -> BTreeMap<String, String> {
    let program = program(&project(), rules);
    program.rules.iter().map(|r| (own(&r.label).to_string(), r.url(&program))).collect()
}

#[test]
fn labels_to_addresses() {
    deep(|| {
        let urls = urls(LAW);
        assert_eq!(urls["207(a)(1)"], "https://www.law.cornell.edu/uscode/text/29/207#a_1");
        assert_eq!(urls["778.113(b)-weekly"], "https://www.ecfr.gov/current/title-29/section-778.113#p-778.113(b)");
        assert_eq!(urls["unlinked"], "");
        assert_eq!(urls["own"], "https://example.org/the-text");
    })
}

#[test]
fn refused() {
    deep(|| {
        let files = Files::new();
        files.refuses("link \".*\" \"https://x.org\"\n", "'link' does not start anything");
        files.refuses("fact f(X)\n    attested by X\nrule 1\n    source \"file:///etc\"\n    p(X)\n\
                       \x20   when\n        f(X)\n", "http or https");
    })
}

#[test]
fn cites() {
    deep(|| {
        let program = program(&project(), &format!("{}{}", LAW, CITES));
        let mut cites: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for r in program.rules.iter().filter(|r| !r.cites.is_empty()) {
            let mut key = own(&r.label).to_string();
            for a in &r.head.as_ref().unwrap().args {
                if let Expr::Lit(v) = a {
                    key.push_str(&format!(" {}", v));
                }
            }
            cites.insert(key, r.cites.iter().map(|c| (c.place.clone(), c.words.clone())).collect());
        }
        let pairs = |p: &[(&str, &str)]| p.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let expected: BTreeMap<String, Vec<(String, String)>> = [
            ("207(a)(2)", pairs(&[("207(a)(2)", "one and one-half times"), ("207(e)", "regular rate"), ("207(a)(1)", "")])),
            ("kinds bonus", pairs(&[("207(e)", "shall not be deemed"), ("207(e)(1)", "")])),
            ("kinds gift", pairs(&[("207(e)", "shall not be deemed"), ("207(e)(2)", "sums paid as gifts"), ("207(e)(3)", "")])),
            ("kinds other", pairs(&[("207(e)", "shall not be deemed")])),
        ].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        assert_eq!(cites, expected);
        let rule = program.rules.iter().find(|r| r.label.ends_with("207(a)(2)")).unwrap();
        assert_eq!(rule.links(&program), [
            "https://www.law.cornell.edu/uscode/text/29/207#a_2:~:text=one%20and%20one%2Dhalf%20times",
            "https://www.law.cornell.edu/uscode/text/29/207#e:~:text=regular%20rate",
            "https://www.law.cornell.edu/uscode/text/29/207#a_1"]);
        let plain = program.rules.iter().find(|r| r.label.ends_with("207(a)(1)")).unwrap();
        assert_eq!(plain.links(&program), [plain.url(&program)]);
    })
}

#[test]
fn cites_refused() {
    deep(|| {
        let files = Files::new();
        let rule = |line: &str| format!("fact f(X)\n    attested by X\nrule 1\n    {}\n    p(X)\n    when\n        f(X)\n", line);
        files.refuses(&rule("cites"), "a place, the words in quotes, or both");
        files.refuses(&rule("cites 207(a) \"\""), "has none");
        files.refuses(&rule("cites 207(a) \"one\" two"), "did not expect 'two'");
        files.refuses("fact cites(X)\n    attested by X\n", "cites");
    })
}

#[test]
fn proofs_carry_them() {
    deep(|| {
        let files = project();
        let mut m = files.model(LAW, "event f(a) = 1 on 2026-01-01 attested by a\n", None);
        let key = m.cells("p").unwrap().keys().next().unwrap().clone();
        let cell = m.cell("p", &key).unwrap();
        let w = m.winner(&cell).unwrap();
        let pairs = render_with_rules(&mut m, Of::Inst(w));
        let named = pairs[0].1.unwrap();
        assert_eq!(named.cited(&m.program).label(), "law/207(a)(1)");
        let lines = serve::proof_lines(&mut m, w);
        assert_eq!(lines[0]["url"], "https://www.law.cornell.edu/uscode/text/29/207#a_1");
    })
}

#[test]
fn every_rule_in_the_law_is_linked() {
    deep(|| {
        for f in brac_files(&root().join("rules")) {
            let program = lang::load(&f, None).unwrap_or_else(|e| panic!("{}", e));
            if ["settlement", "currencies"].contains(&program.main().name.as_str()) {
                continue; // common sense, and a list of units
            }
            let main = program.sources.len() - 1;
            let unlinked: Vec<&str> = program.rules.iter().filter(|r| r.ruleset == main && r.url(&program).is_empty())
                .map(|r| &*r.label).collect();
            assert!(unlinked.is_empty(), "{}: {:?}", f.display(), unlinked);
        }
    })
}

#[test]
fn explain_prints_them() {
    deep(|| {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let argv: Vec<String> = ["explain", root().join("examples").join("ana").join("ledger.brac").to_str().unwrap(), "--links"]
            .iter().map(|s| s.to_string()).collect();
        bracton::cli::main(&argv, &mut out, &mut err);
        assert!(String::from_utf8(out).unwrap().contains("https://www.ecfr.gov/current/title-29/section-778.106"));
    })
}
