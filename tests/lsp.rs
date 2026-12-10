//! The language server: what an editor is told about a file as it is written.

mod common;

use bracton::lsp;
use common::*;
use serde_json::{json, Value as Json};
use std::collections::BTreeMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ERROR: i64 = 1; // the protocol's severities
const WARNING: i64 = 2;

const LAW: &str = r#"public law "the law"

document LAW

fact worked(Person: party, Day: date) = Hours: number "hours worked that day"
    attested by Person

rule 1 "an hour pays ten dollars"
    pay(P, D) = H * $10
    when
        worked(P, D) = H

rule 2 "but nothing on a Sunday"
    overrides 1
    pay(P, D) = $0
    when
        worked(P, D)
        weekday(D) = 7
"#;
const TOML: &str = "name = \"shop\"\ndescription = \"A shop\"\nbracton = \"0.1\"\n";
const DOCUMENT: &str = "name = \"The law\"\nsystem = \"usc\"\ndefault = \"now\"\n\n[editions.now]\ntitle = \"The law as it is\"\nlink = \"https://example.org/law#{section}\"\n";
const CASE: &str = r#"case one "a Monday"

use law

event worked(ana, 2026-03-02) = 8 on 2026-03-02 attested by ana

expect pay(ana, 2026-03-02) = $80
"#;

/// A path as a file: URI.
fn uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

/// The last part of a URI or path.
fn name(uri: &str) -> String {
    uri.rsplit('/').next().unwrap().to_string()
}

struct Editor {
    _files: Files, // the files, kept until the test is done
    server: lsp::Server,
    law: PathBuf,
    case: PathBuf,
}

impl Editor {
    fn new() -> Editor {
        let files = Files::new();
        files.write("bracton.toml", TOML);
        files.write("documents/LAW.toml", DOCUMENT);
        let law = files.write("law.brac", LAW);
        let case = files.write("one.brac", CASE);
        Editor { _files: files, server: lsp::Server::new(), law, case }
    }

    /// Send it; return what was said of each file since, by file name.
    fn tell(&mut self, method: &str, params: Json) -> BTreeMap<String, Json> {
        let out = self.server.handle(&json!({"jsonrpc": "2.0", "method": method, "params": params}), false);
        out.iter().filter(|m| m["method"] == "textDocument/publishDiagnostics")
            .map(|m| (name(m["params"]["uri"].as_str().unwrap()), m["params"]["diagnostics"].clone())).collect()
    }

    fn ask(&mut self, method: &str, path: &Path, params: Json) -> Json {
        let mut all = json!({"textDocument": {"uri": uri(path)}});
        for (k, v) in params.as_object().unwrap() {
            all[k] = v.clone();
        }
        let out = self.server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": all}), false);
        assert_eq!(out.len(), 1, "{:?}", out);
        out[0]["result"].clone()
    }

    fn open(&mut self, path: &Path, text: Option<&str>) -> BTreeMap<String, Json> {
        let text = text.map(String::from).unwrap_or_else(|| std::fs::read_to_string(path).unwrap());
        self.tell("textDocument/didOpen", json!({"textDocument": {"uri": uri(path), "text": text}}))
    }

    fn change(&mut self, path: &Path, text: &str) -> BTreeMap<String, Json> {
        self.tell("textDocument/didChange", json!({"textDocument": {"uri": uri(path)}, "contentChanges": [{"text": text}]}))
    }
}

fn at(text: &str, find: &str, plus: usize) -> Json {
    let (line, l) = text.split('\n').enumerate().find(|(_, l)| l.contains(find)).unwrap();
    json!({"line": line, "character": l.find(find).unwrap() + plus})
}

fn said(pairs: &[(&str, Json)]) -> BTreeMap<String, Json> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}

/// The one problem said of a file.
fn the_problem(said: &BTreeMap<String, Json>, file: &str) -> Json {
    let problems = said[file].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{:?}", problems);
    problems[0].clone()
}

#[test]
fn what_it_says_it_does() {
    deep(|| {
        let mut e = Editor::new();
        let reply = e.server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}), false);
        assert_eq!(reply.len(), 1);
        assert_eq!(reply[0]["result"]["capabilities"]["hoverProvider"], json!(true));
        let reply = e.server.handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "textDocument/rename", "params": {}}), false);
        assert_eq!(reply.len(), 1);
        assert_eq!(reply[0]["error"]["code"], json!(-32601));
    })
}

#[test]
fn a_file_with_nothing_wrong() {
    deep(|| {
        let mut e = Editor::new();
        let law = e.law.clone();
        assert_eq!(e.open(&law, None), said(&[("law.brac", json!([]))]));
    })
}

#[test]
fn what_is_refused_is_shown_where_it_is_and_taken_back() {
    deep(|| {
        let mut e = Editor::new();
        let law = e.law.clone();
        e.open(&law, None);
        let said_now = e.change(&law, &LAW.replace("weekday(D) = 7", "weekday(Day) = 7"));
        let problem = the_problem(&said_now, "law.brac");
        assert_eq!((&problem["severity"], &problem["range"]["start"]["line"]), (&json!(ERROR), &json!(12)));
        assert!(problem["message"].as_str().unwrap().contains("Day"));
        assert_eq!(e.change(&law, LAW), said(&[("law.brac", json!([]))]));
    })
}

#[test]
fn unsaved_rules_are_what_a_case_is_run_on() {
    deep(|| {
        let mut e = Editor::new();
        let (law, case) = (e.law.clone(), e.case.clone());
        e.open(&case, None);
        assert_eq!(e.open(&law, None), said(&[("law.brac", json!([]))])); // nothing new of the case
        let said_now = e.change(&law, &LAW.replace("H * $10", "H * $11"));
        let problem = the_problem(&said_now, "one.brac");
        assert_eq!((&problem["severity"], &problem["range"]["start"]["line"]), (&json!(WARNING), &json!(6)));
        assert!(problem["message"].as_str().unwrap().contains("settled at $80.00, derived $88.00"));
        assert_eq!(std::fs::read_to_string(&law).unwrap(), LAW); // nothing was saved
    })
}

#[test]
fn an_error_in_a_file_that_is_used_is_shown_there() {
    deep(|| {
        let mut e = Editor::new();
        let case = e.case.clone();
        std::fs::write(&e.law, LAW.replace("weekday(D) = 7", "weekday(Day) = 7")).unwrap();
        let said_now = e.open(&case, None);
        assert_eq!(said_now["one.brac"], json!([]));
        assert_eq!(said_now["law.brac"][0]["range"]["start"]["line"], json!(12));
        assert_eq!(e.tell("textDocument/didClose", json!({"textDocument": {"uri": uri(&case)}})),
                   said(&[("law.brac", json!([]))]));
    })
}

#[test]
fn hover() {
    deep(|| {
        let mut e = Editor::new();
        let law = e.law.clone();
        e.open(&law, None);
        let value = |r: Json| r["contents"]["value"].as_str().unwrap().to_string();
        let said_now = value(e.ask("textDocument/hover", &law, json!({"position": at(LAW, "worked(P, D) = H", 2)})));
        assert!(said_now.contains("fact worked(Person: party, Day: date) = Hours: number"), "{}", said_now);
        assert!(said_now.contains("hours worked that day"), "{}", said_now);
        // a declaration's cites, as links
        let text = LAW.replace("    attested by Person\n", "    attested by Person\n    cites 7(b)\n");
        e.change(&law, &text);
        let said_now = value(e.ask("textDocument/hover", &law, json!({"position": at(&text, "worked(P, D) = H", 2)})));
        assert!(said_now.contains("[LAW 7(b)](https://example.org/law#7)"), "{}", said_now);
        e.change(&law, LAW);
        let said_now = value(e.ask("textDocument/hover", &law, json!({"position": at(LAW, "rule 2", 5)})));
        assert!(said_now.contains("but nothing on a Sunday"), "{}", said_now);
        assert!(said_now.contains("(https://example.org/law#2)"), "{}", said_now);
        let said_now = value(e.ask("textDocument/hover", &law, json!({"position": at(LAW, "pay(P, D) = H", 0)})));
        assert!(said_now.contains("concluded by `law/1`, `law/2`"), "{}", said_now);
        assert_eq!(e.ask("textDocument/hover", &law, json!({"position": {"line": 1, "character": 0}})), Json::Null);
    })
}

#[test]
fn where_things_are() {
    deep(|| {
        let mut e = Editor::new();
        let (law, case) = (e.law.clone(), e.case.clone());
        e.open(&case, None);
        e.open(&law, None);

        let mut lines = |path: &Path, text: &str, find: &str, plus: usize| -> Vec<(String, i64)> {
            let found = e.ask("textDocument/definition", path, json!({"position": at(text, find, plus)}));
            found.as_array().unwrap().iter()
                .map(|f| (name(f["uri"].as_str().unwrap()), f["range"]["start"]["line"].as_i64().unwrap())).collect()
        };
        let l = |pairs: &[(&str, i64)]| pairs.iter().map(|(n, k)| (n.to_string(), *k)).collect::<Vec<_>>();

        assert_eq!(lines(&case, CASE, "worked(ana", 1), l(&[("law.brac", 4)]));
        assert_eq!(lines(&case, CASE, "pay(ana", 1), l(&[("law.brac", 7), ("law.brac", 12)]));
        assert_eq!(lines(&law, LAW, "overrides 1", 11), l(&[("law.brac", 7)]));
        assert_eq!(lines(&case, CASE, "use law", 5), l(&[("law.brac", 0)]));
    })
}

#[test]
fn what_a_rule_cites_is_a_link() {
    deep(|| {
        let mut e = Editor::new();
        let law = e.law.clone();
        let text = LAW.replace("    overrides 1\n", "    overrides 1\n    cites \"on a Sunday\"   # the words\n    cites 9\n");
        e.open(&law, Some(&text));
        let links = e.ask("textDocument/documentLink", &law, json!({}));
        let cited: Vec<(i64, i64, String)> = links.as_array().unwrap().iter()
            .filter(|l| l["range"]["start"]["character"].as_i64().unwrap() > 5)
            .map(|l| {
                let (start, end) = (&l["range"]["start"], &l["range"]["end"]);
                (start["line"].as_i64().unwrap(), end["character"].as_i64().unwrap() - start["character"].as_i64().unwrap(),
                 l["target"].as_str().unwrap().to_string())
            }).collect();
        assert_eq!(cited, [(14, 13, "https://example.org/law#2:~:text=on%20a%20Sunday".to_string()),
                           (15, 1, "https://example.org/law#9".to_string())]);
    })
}

#[test]
fn a_rule_is_a_link_to_its_law() {
    deep(|| {
        let mut e = Editor::new();
        let (law, case) = (e.law.clone(), e.case.clone());
        e.open(&law, None);
        let links = e.ask("textDocument/documentLink", &law, json!({}));
        let found: Vec<(i64, &str)> = links.as_array().unwrap().iter()
            .map(|l| (l["range"]["start"]["line"].as_i64().unwrap(), l["target"].as_str().unwrap())).collect();
        assert_eq!(found, [(7, "https://example.org/law#1"), (12, "https://example.org/law#2")]);
        e.open(&case, None);
        let links = e.ask("textDocument/documentLink", &case, json!({}));
        let links = links.as_array().unwrap();
        assert_eq!(links.len(), 1, "{:?}", links);
        assert_eq!(name(links[0]["target"].as_str().unwrap()), "law.brac");
    })
}

#[test]
fn outline_and_names() {
    deep(|| {
        let mut e = Editor::new();
        let law = e.law.clone();
        e.open(&law, None);
        let outline = e.ask("textDocument/documentSymbol", &law, json!({}));
        let found: Vec<(&str, i64, i64)> = outline.as_array().unwrap().iter()
            .map(|s| (s["name"].as_str().unwrap(), s["range"]["start"]["line"].as_i64().unwrap(),
                      s["range"]["end"]["line"].as_i64().unwrap())).collect();
        assert_eq!(found, [("worked", 4, 5), ("1", 7, 10), ("2", 12, 17)]);
        let completion = e.ask("textDocument/completion", &law, json!({"position": {"line": 0, "character": 0}}));
        let names: BTreeMap<&str, &Json> = completion.as_array().unwrap().iter()
            .map(|i| (i["label"].as_str().unwrap(), i)).collect();
        assert_eq!(names["worked"]["detail"], json!("fact worked(Person: party, Day: date) = Hours: number"));
        for n in ["pay", "weekday", "overrides", "party"] {
            assert!(names.contains_key(n), "{}", n);
        }
    })
}

#[test]
fn positions_count_as_the_protocol_does() {
    assert_eq!(lsp::from_utf16("𝒳 = 1", 2), 1);
    assert_eq!(lsp::to_utf16("𝒳 = 1", 1), 2);
}

// ---- Wire

#[test]
fn over_standard_input_and_output() {
    deep(|| {
        let files = Files::new();
        files.write("bracton.toml", TOML);
        files.write("documents/LAW.toml", DOCUMENT);
        let law = files.write("law.brac", &LAW.replace("weekday(D) = 7", "weekday(Day) = 7"));
        let mut server = Command::new(env!("CARGO_BIN_EXE_bracton")).arg("lsp").current_dir(root())
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let mut stdin = server.stdin.take().unwrap();
        let mut replies = BufReader::new(server.stdout.take().unwrap());

        let mut send = |method: &str, params: Json, id: Option<i64>| {
            let mut message = json!({"jsonrpc": "2.0", "method": method, "params": params});
            if let Some(id) = id {
                message["id"] = json!(id);
            }
            lsp::write_message(&mut stdin, &message);
        };

        send("initialize", json!({}), Some(1));
        assert_eq!(lsp::read_message(&mut replies).unwrap()["result"]["serverInfo"]["name"], json!("bracton"));
        send("textDocument/didOpen", json!({"textDocument": {"uri": uri(&law), "text": std::fs::read_to_string(&law).unwrap()}}), None);
        let said_now = lsp::read_message(&mut replies).unwrap();
        assert_eq!(said_now["params"]["diagnostics"][0]["range"]["start"]["line"], json!(12));
        send("shutdown", json!({}), Some(2));
        assert_eq!(lsp::read_message(&mut replies).unwrap(), json!({"jsonrpc": "2.0", "id": 2, "result": null}));
        send("exit", json!({}), None);
        drop(stdin);

        let started = Instant::now();
        let status = loop {
            if let Some(status) = server.try_wait().unwrap() {
                break status;
            }
            if started.elapsed() > Duration::from_secs(30) {
                let _ = server.kill();
                panic!("the server did not exit");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let mut errors = String::new();
        std::io::Read::read_to_string(&mut server.stderr.take().unwrap(), &mut errors).unwrap();
        assert_eq!((status.code(), errors.as_str()), (Some(0), ""));
    })
}

#[test]
fn changes_with_more_behind_them_are_checked_once() {
    deep(|| {
        let files = Files::new();
        files.write("bracton.toml", TOML);
        files.write("documents/LAW.toml", DOCUMENT);
        let law = files.write("law.brac", LAW);
        let mut server = lsp::Server::new();

        server.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didOpen",
                              "params": {"textDocument": {"uri": uri(&law), "text": LAW}}}), false);
        let mut change = |text: String, more: bool| {
            server.handle(&json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
                "textDocument": {"uri": uri(&law)}, "contentChanges": [{"text": text}]}}), more)
        };
        assert_eq!(change(LAW.replace("weekday(D)", "weekday(Day)"), true), Vec::<Json>::new());
        let said_now = change(LAW.replace("weekday(D)", "weekday(Dy)"), false);
        assert_eq!(said_now[0]["params"]["diagnostics"][0]["message"].as_str().unwrap().matches("Dy").count(), 1);
    })
}

/// Section 2 of the law, as documents/ keeps its text.
const SECTION: &str = r#"{"section": "2", "title": "Sundays", "paras": [
 {"c": "(a)", "i": 0, "h": 0, "t": "(a) Nothing is paid for work on a Sunday."},
 {"c": "(a)(1)", "i": 1, "h": 0, "t": "(1) Easter is a Sunday."},
 {"c": "(b)", "i": 0, "h": 0, "t": "(b) A holiday is not a Sunday."}]}"#;

#[test]
fn what_the_text_kept_does_not_bear_out_is_a_warning() {
    deep(|| {
        let mut e = Editor::new();
        e._files.write("documents/LAW/now/2.json", SECTION);
        let law = e.law.clone();
        let cites = "    cites 2(a) \"work on a Sunday\"\n    cites 2(b) \"work on a Sunday\"\n    cites 2(c)\n    cites 2(b) \"a fortnight\"\n    cites 3 \"Monday\"\n    cites 4\n";
        let text = LAW.replace("    overrides 1\n", &format!("    overrides 1\n{}", cites));
        let said_now = e.open(&law, Some(&text));
        let found: Vec<(i64, i64, String)> = said_now["law.brac"].as_array().unwrap().iter()
            .map(|d| (d["severity"].as_i64().unwrap(), d["range"]["start"]["line"].as_i64().unwrap(),
                      d["message"].as_str().unwrap().to_string())).collect();
        assert_eq!(found, [(WARNING, 15, "LAW@now 2 says 'work on a Sunday', but not at (b)".to_string()),
                           (WARNING, 16, "LAW@now 2 has no (c)".to_string()),
                           (WARNING, 18, "LAW@now 3 is not kept in documents".to_string())]);
        // a place named without words points at law whose text need not be kept: line 19 is silent
    })
}

#[test]
fn hovering_on_a_cite_shows_the_text_it_cites() {
    deep(|| {
        let mut e = Editor::new();
        e._files.write("documents/LAW/now/2.json", SECTION);
        let law = e.law.clone();
        let text = LAW.replace("    overrides 1\n", "    overrides 1\n    cites 2(a) \"work on a Sunday\"\n");
        e.open(&law, Some(&text));
        let found = e.ask("textDocument/hover", &law, json!({"position": at(&text, "2(a) \"", 1)}));
        let value = found["contents"]["value"].as_str().unwrap();
        assert_eq!(value, "[**LAW 2(a)**](https://example.org/law#2)\n\n(a) Nothing is paid for work on a Sunday.\n\n(1) Easter is a Sunday.");
    })
}
