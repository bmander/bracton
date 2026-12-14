//! Documents, as a project writes them down, and the places in them labels and cites name.

mod common;

use bracton::lang::{self, Cited, Program};
use common::*;

const PROJECT: &str = "name = \"law\"\ndescription = \"Some law\"\nbracton = \"0.1\"\n";

const USC29: &str = r#"name = "Title 29, United States Code"
system = "usc"
default = "2024"

[editions.2024]
title = "United States Code, 2024 edition"
link = "https://www.law.cornell.edu/uscode/text/29/{section}#{path|_}"
notes = "https://www.govinfo.gov/link/uscode/29/{section}?type=usc&year=2024&link-type=html"

[editions.2018]
title = "United States Code, 2018 edition"
link = "https://www.govinfo.gov/link/uscode/29/{section}?type=usc&year=2018&link-type=html"
"#;

const CFR29: &str = r#"name = "Title 29, Code of Federal Regulations"
system = "cfr"
default = "current"

[editions.current]
title = "Electronic Code of Federal Regulations"
link = "https://www.ecfr.gov/current/title-29/section-{section}#p-{section}{path}"

[editions.current.links]
"541" = "https://www.ecfr.gov/current/title-29/part-541"
"541.600" = "https://www.ecfr.gov/current/title-29/section-541.600"
"#;

const PL: &str = r#"name = "Public laws, as the notes of the Code set them out"
system = "usc"
family = '\d+-\d+'
noted = true
"#;

const RULES: &str = r#"public law
document USC29 207
document CFR29

fact f(X) = V
    attested by X
rule 207(a)(1)-first
    cites "one and one-half times"
    cites USC29 213(a)(1) "bona fide executive"
    cites USC29@2018 207(e)
    cites CFR29 778.113(b) "weekly"
    cites USC29@2018 "the old text"
    cites PL99-150 "amendment by"
    cites PL99-150 8(c) "effective"
    p(X) = V
    when
        f(X) = V
rule 778.113(b)-weekly
    q(X) = V
    when
        f(X) = V
rule 541.602(a)
    q2(X) = V
    when
        f(X) = V
rule alone
    r(X) = V
    when
        f(X) = V
rule (e)(2)
    s(X) = V
    when
        f(X) = V
rule PL99-150.8(c)
    t(X) = V
    when
        f(X) = V
rule PL99-150-before-1986
    u(X) = V
    when
        f(X) = V
"#;

fn project(files: &Files) {
    files.write("bracton.toml", PROJECT);
    files.write("documents/USC29.toml", USC29);
    files.write("documents/CFR29.toml", CFR29);
    files.write("documents/PL.toml", PL);
}

fn load(files: &Files, rules: &str) -> Result<Program, lang::LangError> {
    let path = files.write("rules/law.brac", rules);
    lang::load(&path, None)
}

fn url(program: &Program, label: &str) -> String {
    let r = program.rules.iter().find(|r| r.label.split_once('/').unwrap().1 == label).unwrap();
    r.url(program)
}

#[test]
fn labels_are_places_in_the_files_documents() {
    let files = Files::new();
    project(&files);
    let program = load(&files, RULES).unwrap_or_else(|e| panic!("{}", e));
    assert_eq!(url(&program, "207(a)(1)-first"), "https://www.law.cornell.edu/uscode/text/29/207#a_1");
    assert_eq!(url(&program, "778.113(b)-weekly"), "https://www.ecfr.gov/current/title-29/section-778.113#p-778.113(b)");
    // a section's own link, before its part's
    assert_eq!(url(&program, "541.602(a)"), "https://www.ecfr.gov/current/title-29/part-541");
    // a label in no document's form is about the place the file is
    assert_eq!(url(&program, "alone"), "https://www.law.cornell.edu/uscode/text/29/207");
    assert_eq!(url(&program, "(e)(2)"), "https://www.law.cornell.edu/uscode/text/29/207#e_2");
    // a public law is as the notes of the section the file is about set it out
    let notes = "https://www.govinfo.gov/link/uscode/29/207?type=usc&year=2024&link-type=html";
    assert_eq!(url(&program, "PL99-150.8(c)"), notes);
    assert_eq!(url(&program, "PL99-150-before-1986"), notes);
}

#[test]
fn cites_name_documents_editions_and_places() {
    let files = Files::new();
    project(&files);
    let program = load(&files, RULES).unwrap_or_else(|e| panic!("{}", e));
    let r = program.rules.iter().find(|r| r.label.ends_with("/207(a)(1)-first")).unwrap();
    let got: Vec<(String, String, String)> = r.cites.iter().map(|c| (c.document.clone(), c.place.clone(), c.url(&program)))
        .collect();
    let notes = "https://www.govinfo.gov/link/uscode/29/207?type=usc&year=2024&link-type=html";
    let want = [
        ("", "207(a)(1)-first", "https://www.law.cornell.edu/uscode/text/29/207#a_1:~:text=one%20and%20one%2Dhalf%20times"),
        ("USC29", "213(a)(1)", "https://www.law.cornell.edu/uscode/text/29/213#a_1:~:text=bona%20fide%20executive"),
        ("USC29@2018", "207(e)", "https://www.govinfo.gov/link/uscode/29/207?type=usc&year=2018&link-type=html"),
        ("CFR29", "778.113(b)", "https://www.ecfr.gov/current/title-29/section-778.113#p-778.113(b):~:text=weekly"),
        ("USC29@2018", "", ""),
        ("", "PL99-150", &format!("{}#:~:text=amendment%20by", notes)),
        ("PL99-150", "8(c)", &format!("{}#:~:text=effective", notes)),
    ];
    let want: Vec<(String, String, String)> = want.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect();
    assert_eq!(got, want);
    let place = program.cite_place(&r.cites[1]).unwrap();
    assert_eq!(place.written(), "USC29 213(a)(1)");
    assert_eq!(place.edition.unwrap().name, "2024");
    assert_eq!(program.cite_place(&r.cites[2]).unwrap().edition.unwrap().name, "2018");
}

#[test]
fn a_file_says_which_edition_it_means() {
    let files = Files::new();
    project(&files);
    let rules = RULES.replace("document USC29 207", "document USC29@2018 207");
    let program = load(&files, &rules).unwrap_or_else(|e| panic!("{}", e));
    assert_eq!(url(&program, "207(a)(1)-first"), "https://www.govinfo.gov/link/uscode/29/207?type=usc&year=2018&link-type=html");
    let r = program.rules.iter().find(|r| r.label.ends_with("/207(a)(1)-first")).unwrap();
    // a cite of the same document without an edition means the file's
    assert_eq!(program.cite_place(&r.cites[1]).unwrap().edition.unwrap().name, "2018");
}

#[test]
fn declarations_cite_and_are_defined_in_places() {
    let files = Files::new();
    project(&files);
    let rules = RULES.replace("fact f(X) = V\n    attested by X\n", "fact f(X) = V \"hours worked\"\n    attested by X\n    cites 207(a)(1) \"hours\"\n    cites CFR29 778.113(b)\n    defined in 207(e), CFR29 778.109, USC29@2018 213(a)\n");
    let program = load(&files, &rules).unwrap_or_else(|e| panic!("{}", e));
    let f = &program.facts["f"];
    let urls = |cites: &[lang::Cite]| -> Vec<String> { cites.iter().map(|c| c.url(&program)).collect() };
    assert_eq!(urls(&f.cites), ["https://www.law.cornell.edu/uscode/text/29/207#a_1:~:text=hours",
                                "https://www.ecfr.gov/current/title-29/section-778.113#p-778.113(b)"]);
    assert_eq!(urls(&f.defined_at), ["https://www.law.cornell.edu/uscode/text/29/207#e",
                                     "https://www.ecfr.gov/current/title-29/section-778.109",
                                     "https://www.govinfo.gov/link/uscode/29/213?type=usc&year=2018&link-type=html"]);
    assert_eq!(f.defined_in, "207(e), CFR29 778.109, USC29@2018 213(a)");
    // a term, a judgment and a stub take cites as well
    let more = "term t(X) = V \"a term\"\n    cites 207(b)\nstub w(X) \"a stub\"\n    cites USC29 213\n";
    let program = load(&files, &format!("{}{}", RULES, more)).unwrap_or_else(|e| panic!("{}", e));
    assert_eq!(urls(&program.terms["t"].cites), ["https://www.law.cornell.edu/uscode/text/29/207#b"]);
    assert_eq!(urls(&program.terms["w"].cites), ["https://www.law.cornell.edu/uscode/text/29/213"]);
    // and are refused as a rule's are
    let refused = |rules: &str, saying: &str| match load(&files, rules) {
        Ok(_) => panic!("not refused, expected {:?}:\n{}", saying, rules),
        Err(e) => matches(&e, saying),
    };
    let fact = |line: &str| format!("public law\ndocument USC29\nfact f(X) = V\n    attested by X\n    {}\n", line);
    refused(&fact("cites \"hours\""), "a fact has no label to be a place: cites names the place");
    refused(&fact("cites USC26 62"), "cites USC26: there is no such document");
    refused(&fact("defined in USC26 62"), "cites USC26: there is no such document");
    refused(&fact("defined in 207(a) and 207(b)"), "defined in takes places, .*; not '207\\(a\\) and 207\\(b\\)'");
}

#[test]
fn a_source_names_a_place_in_a_document() {
    let files = Files::new();
    project(&files);
    let rules = RULES.replace("rule alone\n", "rule alone\n    source USC29@2018 207(e)\n")
        .replace("rule (e)(2)\n", "rule (e)(2)\n    source CFR29 778.113(b)\n");
    let program = load(&files, &rules).unwrap_or_else(|e| panic!("{}", e));
    assert_eq!(url(&program, "alone"), "https://www.govinfo.gov/link/uscode/29/207?type=usc&year=2018&link-type=html");
    assert_eq!(url(&program, "(e)(2)"), "https://www.ecfr.gov/current/title-29/section-778.113#p-778.113(b)");
    let refused = |rules: &str, saying: &str| match load(&files, rules) {
        Ok(_) => panic!("not refused, expected {:?}:\n{}", saying, rules),
        Err(e) => matches(&e, saying),
    };
    refused(&RULES.replace("rule alone\n", "rule alone\n    source USC26 62\n"), "cites USC26: there is no such document");
    refused(&RULES.replace("rule alone\n", "rule alone\n    source USC29 207 213\n"), "a source is an http or https address in quotes, or a document");
    refused(&RULES.replace("rule alone\n", "rule alone\n    source \"ftp://law\"\n"), "a source is an http or https address");
}

#[test]
fn public_laws_are_noted_under_the_section_a_file_says() {
    let files = Files::new();
    project(&files);
    let rules = RULES.replace("document CFR29\n", "document CFR29\ndocument PL 213\n");
    let program = load(&files, &rules).unwrap_or_else(|e| panic!("{}", e));
    let under213 = "https://www.govinfo.gov/link/uscode/29/213?type=usc&year=2024&link-type=html";
    assert_eq!(url(&program, "PL99-150.8(c)"), under213);
    // the file is still about 207
    assert_eq!(url(&program, "alone"), "https://www.law.cornell.edu/uscode/text/29/207");
    let refused = |rules: &str, saying: &str| match load(&files, rules) {
        Ok(_) => panic!("not refused, expected {:?}:\n{}", saying, rules),
        Err(e) => matches(&e, saying),
    };
    refused("public law\ndocument USC29 207\ndocument PL\n", "document PL says under which section the notes set out the laws");
    refused("public law\ndocument USC29 207\ndocument PL@2024 213\n", "document PL says under which section");
}

/// Section 207 of the 2024 edition with the notes under it that name a law the rules cite.
const NOTED: &str = r#"{"section": "207", "title": "Maximum hours", "paras": [
 {"c": "(a)", "i": 0, "h": 0, "t": "(a) one and one-half times"}],
 "notes": [
 {"h": "Effective Date of 1985 Amendment", "pl": ["99-150"], "t": "Amendment by Pub. L. 99-150 effective April 15, 1986."},
 {"h": "Short Title", "pl": ["75-718"], "t": "This chapter may be cited as the Fair Labor Standards Act."}]}"#;

#[test]
fn check_finds_a_public_law_in_the_notes_that_name_it() {
    deep(|| {
        let files = Files::new();
        project(&files);
        files.write("documents/USC29/2024/207.json", NOTED);
        let rules = "public law\ndocument USC29 207\n\nfact f(X) = V\n    attested by X\nrule 207(a)\n    \
            cites PL99-150 2(a) \"effective April 15, 1986\"\n    cites PL99-150 \"the Fair Labor Standards Act\"\n    \
            cites PL99-150 \"overtime\"\n    cites PL98-1 \"anything\"\n    p(X) = V\n    when\n        f(X) = V\n";
        let path = files.write("law.brac", rules);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = bracton::cli::main(&["check".to_string(), path.to_str().unwrap().to_string()], &mut out, &mut err);
        let out = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = out.lines().take(3).collect();
        assert_eq!(lines, [
            "law.brac:10: the notes under USC29@2024 207 do not name Pub. L. 98-1",
            "law.brac:8: the notes under USC29@2024 207 say 'the Fair Labor Standards Act', but not where they name Pub. L. 99-150",
            "law.brac:9: the notes under USC29@2024 207 that name Pub. L. 99-150 do not say 'overtime'",
        ], "{}", out);
        assert_eq!(code, 1);
        // what an editor shows of it: the notes that name it
        let program = lang::load(&path, None).unwrap_or_else(|e| panic!("{}", e));
        let place = program.cite_place(&program.rules[0].cites[0]).unwrap();
        assert_eq!(bracton::cite::provision(&place, &files.dir).unwrap(),
                   "**Effective Date of 1985 Amendment**\n\nAmendment by Pub. L. 99-150 effective April 15, 1986.");
    })
}

#[test]
fn documents_refused() {
    let files = Files::new();
    project(&files);
    let refused = |rules: &str, saying: &str| match load(&files, rules) {
        Ok(_) => panic!("not refused, expected {:?}:\n{}", saying, rules),
        Err(e) => matches(&e, saying),
    };
    refused("public law\ndocument USC26\n", "there is no document 'USC26' in .*documents: it has CFR29, PL, USC29");
    refused("public law\ndocument USC29@1999\n", "USC29 has no edition '1999': it has 2018, 2024");
    refused("public law\ndocument USC29 not-a-section\n", "'not-a-section' is not a place in USC29");
    refused("public law\ndocument USC29\ndocument USC29 207\n", "document USC29 is named twice");
    refused("public law\ndocument USC29 207 213\n", "document takes a document's code");
    let rule = |cite: &str| format!("public law\ndocument USC29\nfact f(X) = V\n    attested by X\nrule 1\n    {}\n    p(X) = V\n    when\n        f(X) = V\n", cite);
    refused(&rule("cites USC26 62(a)"), "cites USC26: there is no such document");
    refused(&rule("cites USC29@1999 207"), "cites USC29@1999: USC29 has no edition '1999'");
    refused(&rule("cites USC29 seven"), "cites USC29 seven: not a place in USC29");
    refused(&rule("cites 207(a) 207(b)"), r"cites names a document, then a place in it; '207\(a\)' is not a document's code");
    // outside a project there are no documents
    let alone = Files::new();
    let path = alone.write("law.brac", "public law\ndocument USC29\n");
    matches(&lang::load(&path, None).err().unwrap(), "document USC29 needs a project");
    let path = alone.write("law.brac", &rule("cites USC29 207").replace("document USC29\n", ""));
    matches(&lang::load(&path, None).err().unwrap(), "cites USC29: a file outside a project has no documents");
}

#[test]
fn registries_refused() {
    let refused = |name: &str, text: &str, saying: &str| {
        let files = Files::new();
        files.write("bracton.toml", PROJECT);
        files.write(&format!("documents/{}", name), text);
        match load(&files, "public law\ndocument USC29\n") {
            Ok(_) => panic!("not refused, expected {:?}", saying),
            Err(e) => matches(&e, saying),
        }
    };
    refused("USC29.toml", &format!("colour = \"red\"\n{}", USC29), "colour is not known here");
    refused("USC29.toml", &USC29.replace("system = \"usc\"", "system = \"roman\""), "system is one of usc, rcw, .*; not 'roman'");
    refused("USC29.toml", &USC29.replace("default = \"2024\"", "default = \"2025\""), "the default edition, '2025', is not among its editions");
    refused("USC29.toml", &USC29.replace("{path|_}", "{subsection}"), r"a link fills \{section\}.*; not \{subsection\}");
    refused("USC29.toml", &USC29.replace("https://www.law.cornell.edu", "ftp://law"), "a link is to an http or https address");
    refused("USC 29.toml", USC29, "a document's code is letters, digits and _");
}

#[test]
fn every_document_in_the_project_is_read() {
    let program = lang::load(&root().join("rules").join("fica.brac"), None).unwrap_or_else(|e| panic!("{}", e));
    let _ = program; // the project's own documents load, whatever the rules name
    let registry = bracton::cite::Registry::read(&root()).unwrap_or_else(|e| panic!("{}", e.0));
    for (code, work) in &registry.works {
        assert!(work.noted || work.edition("").is_some(), "{} has no default edition", code);
    }
}

/// Section 207 of the 2024 edition, as documents/ keeps its text.
const S207: &str = r#"{"section": "207", "title": "Maximum hours", "paras": [
 {"c": "(a)", "i": 0, "h": 1, "t": "(a) Employees engaged in interstate commerce"},
 {"c": "(a)(1)", "i": 1, "h": 0, "t": "(1) a rate not less than one and one-half times the regular rate"},
 {"c": "(b)", "i": 0, "h": 0, "t": "(b) Something bona fide executive, weekly."}]}"#;

#[test]
fn check_sets_each_cite_beside_the_text_kept() {
    deep(|| {
        let files = Files::new();
        project(&files);
        files.write("documents/USC29/2024/207.json", S207);
        let rules = RULES.replace("    cites USC29 213(a)(1) \"bona fide executive\"\n",
                                  "    cites USC29 207(b) \"one and one-half\"\n    cites USC29 207(c)\n    cites USC29 207(a) \"double time\"\n    cites USC29 213(a)(1) \"bona fide executive\"\n");
        let path = files.write("law.brac", &rules);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let argv: Vec<String> = vec!["check".into(), path.to_str().unwrap().into()];
        let code = bracton::cli::main(&argv, &mut out, &mut err);
        let out = String::from_utf8(out).unwrap();
        assert_eq!(code, 1, "{}", out);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines, [
            "law.brac:10: USC29@2024 207 has no (c)",
            "law.brac:9: USC29@2024 207 says 'one and one-half', but not at (b)",
            "law.brac:11: USC29@2024 207 does not say 'double time' in the text kept of it",
            "law.brac:12: USC29@2024 213 is not kept in documents",
            "law.brac:16: the notes under USC29@2024 207 are not kept in documents",
            "law.brac:17: the notes under USC29@2024 207 are not kept in documents",
            "10 cites in 1 files:",
            "       1 found where they cite",
            "       1 cite a subdivision the section does not have",
            "       1 quote words found in the section, not at the subdivision cited",
            "       1 quote words not in the section's text as kept (a table or a note, perhaps)",
            "       3 quote a section whose text is not kept in documents/",
            "       3 cite what no text is kept of, quoting nothing of it, or another edition or document",
        ], "{}", out);
    })
}

#[test]
fn a_gloss_that_ends_with_where_the_law_says_it_is_found() {
    use bracton::cite::gloss_cites;
    assert_eq!(gloss_cites("net short-term capital loss (section 1222(6))"), Some("section 1222(6)"));
    assert_eq!(gloss_cites("the date of death (RCW 83.100.046(1)(a), (4), (8))"), Some("RCW 83.100.046(1)(a), (4), (8)"));
    assert_eq!(gloss_cites("recovered (Pub. L. 98-369, section 171(c))"), Some("Pub. L. 98-369, section 171(c)"));
    assert_eq!(gloss_cites("the cost of goods sold (Treas. Reg. 1.61-3(a))."), Some("Treas. Reg. 1.61-3(a)"));
    // words of the gloss's own, in a parenthesis or after it, are not a citation alone
    assert_eq!(gloss_cites("medical care (as defined in section 213(d))"), None);
    assert_eq!(gloss_cites("wages (section 3121(a), without its dollar limit)"), None);
    assert_eq!(gloss_cites("a section of part II (sections 71 to 91) not yet encoded"), None);
    assert_eq!(gloss_cites("net short-term capital loss"), None);
}

#[test]
fn choice_cites_in_types_and_declarations() {
    deep(|| {
        let files = Files::new();
        project(&files);
        files.write("documents/USC29/2024/207.json", S207);
        let text = concat!(
            "public law \"Wages\"\n",
            "document USC29 207\n",
            "types\n",
            "    Kind: one of (\n",
            "        :overtime \"overtime\" cites 207(a)(1) \"one and one-half\",\n",
            "        :exec \"executive\" cites 207(b) \"weekly\" cites 207(c)\n",
            "    )\n",
            "fact job(W: party) = K: one of (\n",
            "        :a \"alpha\" cites 207(a) \"interstate commerce\",\n",
            "        :b \"beta\"\n",
            "    )\n",
            "    attested by W\n",
            "fact claim(W: party, Kind)\n",
            "    attested by W\n",
        );
        let path = files.write("law.brac", text);
        let program = bracton::lang::load(&path, None).unwrap();
        let findings = program.check_cites();
        // 4 cites in total across types (lines 5, 6, 6) and inline decl (line 9):
        // 3 found where cited, 1 missing subdivision (207(c) at exact line 6!)
        assert_eq!(findings.len(), 4, "{:?}", findings);
        let bad: Vec<_> = findings.iter()
            .filter(|(_, f, _)| !matches!(f, bracton::cite::Found::Bears))
            .map(|(c, _, msg)| (c.where_.line, msg.as_str())).collect();
        assert_eq!(bad, vec![(6, "USC29@2024 207 has no (c)")]);
        // Refusal: choice cite without a place
        let bad_path = files.write("bad.brac", concat!(
            "public bad\n",
            "document USC29 207\n",
            "types\n",
            "    Kind: one of (:a \"alpha\" cites \"one and one-half\")\n",
        ));
        let err = bracton::lang::load(&bad_path, None).unwrap_err().to_string();
        assert!(err.contains("a choice has no label to be a place"), "{}", err);
    })
}
