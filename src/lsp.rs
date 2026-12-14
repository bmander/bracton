//! A language server: what an editor needs to check Bracton as it is written.
//!
//! ```text
//! bracton lsp
//! ```
//!
//! Speaks the Language Server Protocol on standard input and output. For each open file it reads
//! the program that file and all it uses make, with the editor's unsaved text in place of what is
//! saved, and reports:
//!
//! - what is refused, and the warnings, where they are;
//! - for a case, each expectation its outcome does not meet;
//! - on hover, what a predicate is declared as, and for a rule its gloss and where its text is
//!   published;
//! - where a predicate is declared or concluded, where a rule named by `overrides` is, and the file
//!   a `use` line means;
//! - each rule's label as a link to the law it encodes;
//! - the file's outline, and the names that can be written.
//!
//! The parser stops at the first thing it refuses, so one error is shown at a time. A change is
//! checked against the open files that read the changed one, and only once the editor has nothing
//! more waiting to be read.

use crate::engine::{Model, Suppose};
use crate::lang::{self, Cited, Decl, Expr, Program, Rule};
use crate::proof::unmet;
use crate::where_::Where;
use crate::{cite, fs, names, project, text};
use indexmap::{IndexMap, IndexSet};
use regex::Regex;
use serde_json::{json, Map, Value as Json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::OnceLock;

const ERROR: i64 = 1;
const WARNING: i64 = 2;
const FUNCTION: i64 = 3;
const KEYWORD: i64 = 14;
// lines that write labels, or a file
const LABELLED: [&str; 7] = ["rule", "table", "contradiction", "exclusive", "overrides", "disapplies", "use"];

fn head() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(
        r#"^(?:(?:rule|table|contradiction|exclusive)\s+(?P<label>[^\s"]+)|(?:fact|term|judgment|event)\s+(?P<pred>[^\s"(]+))"#).unwrap())
}

fn symbol_kind(kind: &str) -> i64 {
    match kind {
        "rule" | "contradiction" | "exclusive" => 12,
        "table" => 18,
        "fact" => 8,
        "term" => 14,
        "judgment" => 11,
        "event" => 24,
        _ => 0,
    }
}

// ---------------------------------------------------------------- text and places

/// The character index of a byte index.
fn chars_to(text: &str, byte: usize) -> usize {
    text[..byte].chars().count()
}

fn char_slice(text: &str, start: usize, end: usize) -> String {
    text.chars().skip(start).take(end.saturating_sub(start)).collect()
}

pub fn path_of(uri: &str) -> PathBuf {
    let rest = match uri.split_once("://") {
        Some((_, rest)) => match rest.find('/') {
            Some(i) => &rest[i..],
            None => "",
        },
        None => uri.split_once(':').map(|x| x.1).unwrap_or(uri),
    };
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    PathBuf::from(text::percent_decoded(rest, false))
}

/// A path as a file: URI.
pub fn as_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for b in path.to_string_lossy().as_bytes() {
        if b.is_ascii_alphanumeric() || b"_.-~/".contains(b) {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// The index into the line of a position the protocol counts in UTF-16 code units.
pub fn from_utf16(line: &str, units: i64) -> usize {
    let mut units = units;
    let mut i = 0;
    for c in line.chars() {
        if units <= 0 {
            break;
        }
        units -= if (c as u32) > 0xFFFF { 2 } else { 1 };
        i += 1;
    }
    i
}

pub fn to_utf16(line: &str, index: usize) -> usize {
    line.chars().take(index).map(|c| if (c as u32) > 0xFFFF { 2 } else { 1 }).sum()
}

fn span(line_no: usize, line: &str, start: usize, end: usize) -> Json {
    json!({"start": {"line": line_no, "character": to_utf16(line, start)},
           "end": {"line": line_no, "character": to_utf16(line, end)}})
}

fn point(uri: &str, line_no: usize) -> Json {
    let at = json!({"line": line_no, "character": 0});
    json!({"uri": uri, "range": {"start": at, "end": at}})
}

fn signature(kind: &str, decl: &Decl) -> String {
    let args: Vec<String> = decl.atom.args.iter().enumerate().map(|(i, a)| {
        let name = match a { Expr::Var(n) => n.to_string(), _ => String::new() };
        match decl.type_of(i) {
            Some(t) => format!("{}: {}{}", name, t, if t.note.is_empty() { String::new() } else { format!(" \"{}\"", t.note) }),
            None => name,
        }
    }).collect();
    let mut text = format!("{} {}({})", kind, decl.atom.pred, args.join(", "));
    if let Expr::Var(n) = &decl.atom.value {
        text += &format!(" = {}", n);
        if let Some(t) = &decl.value_type {
            text += &format!(": {}", t);
        }
    }
    text
}

fn declared<'a>(program: &'a Program, pred: &str) -> Option<(&'static str, &'a Decl)> {
    if let Some(d) = program.facts.get(pred) {
        return Some(("fact", d));
    }
    if let Some(d) = program.terms.get(pred) {
        return Some(("term", d));
    }
    program.judgments.get(pred).map(|d| ("judgment", d))
}

fn concluding<'a>(program: &'a Program, pred: &str) -> Vec<&'a Rule> {
    program.rules.iter().filter(|r| &*r.key.pred == pred && r.head.is_some()).collect()
}

/// `"..."` or a run of what is not whitespace: (text, start, end) in characters.
fn words_of(code: &str) -> Vec<(String, usize, usize)> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '"' {
            if let Some(j) = chars[i + 1..].iter().position(|&c| c == '"') {
                let end = i + 1 + j + 1;
                out.push((chars[i..end].iter().collect(), i, end));
                i = end;
                continue;
            }
        }
        if text::is_space(chars[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && !text::is_space(chars[i]) {
            i += 1;
        }
        out.push((chars[start..i].iter().collect(), start, i));
    }
    out
}

/// (kind, text, start, end) for each rule label a line writes, or the file it uses, as written:
/// the word after `rule`, `table`, `contradiction`, `exclusive` or `use`, and those after
/// `overrides` or `disapplies`. Positions are in characters.
pub fn labels(line: &str) -> Vec<(&'static str, String, usize, usize)> {
    let code = lang::strip_comment(line);
    let first = if text::strip(code).is_empty() { "" } else { lang::word(code) };
    let mut out = vec![];
    if !LABELLED.contains(&first) {
        return out;
    }
    let at = code.find(first).unwrap();
    let offset = chars_to(code, at) + first.chars().count();
    let after = &code[at + first.len()..];
    for (text, start, end) in words_of(after) {
        if first == "disapplies" && text == "for" {
            return out;
        }
        if (first == "overrides" || first == "disapplies") && text == "all" {
            continue;
        }
        out.push((if first == "use" { "use" } else { "label" }, text, offset + start, offset + end));
        if first != "overrides" && first != "disapplies" {
            return out; // only the first word after it
        }
    }
    out
}

/// A character that joins a word, as `cites` is told apart from the words around it.
fn is_word_char(c: char) -> bool {
    lang::is_word_char(c) || c == '-'
}

/// (start, end) of what follows each `cites` a line writes: a place, words in quotes, or both.
pub fn cited(line: &str) -> Vec<(usize, usize)> {
    let code: Vec<char> = lang::strip_comment(line).chars().collect();
    let mut marks: Vec<(usize, usize)> = vec![];
    let mut i = 0;
    while i < code.len() {
        if code[i] == '"' {
            if let Some(j) = code[i + 1..].iter().position(|&c| c == '"') {
                i += j + 2;
                continue;
            }
        }
        let word: String = code[i..(i + 5).min(code.len())].iter().collect();
        if word == "cites" && (i == 0 || !is_word_char(code[i - 1]))
            && (i + 5 >= code.len() || !is_word_char(code[i + 5])) {
            marks.push((i, i + 5));
            i += 5;
            continue;
        }
        i += 1;
    }
    let mut out = vec![];
    for (k, &(_, end)) in marks.iter().enumerate() {
        let mut until = marks.get(k + 1).map(|m| m.0).unwrap_or(code.len());
        let (mut quoted, mut depth) = (false, 0usize);
        let mut j = end;
        while j < until {
            let c = code[j];
            if quoted {
                if c == '"' {
                    if j + 1 < until && code[j + 1] == '"' {
                        j += 2;
                        continue;
                    }
                    quoted = false;
                }
            } else if c == '"' {
                quoted = true;
            } else if c == '(' {
                depth += 1;
            } else if c == ')' {
                if depth == 0 {
                    until = j;
                    break;
                }
                depth -= 1;
            } else if c == ',' && depth == 0 {
                until = j;
                break;
            }
            j += 1;
        }
        let text: String = code[end..until].iter().collect();
        if !text::strip(&text).is_empty() {
            let start = end + text.chars().count() - text::lstrip(&text).chars().count();
            out.push((start, start + text::strip(&text).chars().count()));
        }
    }
    out
}

// ---------------------------------------------------------------- the server

pub struct Document {
    pub uri: String,
    pub path: PathBuf, // resolved
    pub text: String,
    program: Option<Rc<Program>>,            // as it last read without being refused
    reads: Option<HashSet<PathBuf>>,         // the files of that reading; None if the last was refused
    rules: HashMap<Rc<str>, Vec<usize>>,     // label: the rules of the program with it
    found: Vec<(String, Json)>,              // (uri, diagnostic), from the last check
}

impl Document {
    fn lines(&self) -> Vec<&str> {
        self.text.split('\n').collect()
    }

    fn line(&self, n: i64) -> String {
        usize::try_from(n).ok().and_then(|n| self.text.split('\n').nth(n)).unwrap_or("").to_string()
    }

    fn as_saved(&self) -> bool {
        std::fs::read_to_string(&self.path).map(|t| t == self.text).unwrap_or(false)
    }
}

type Answer = Result<Json, String>;

fn key_error(k: &str) -> String {
    format!("KeyError: {}", text::repr(k))
}

fn at<'a>(v: &'a Json, path: &[&str]) -> Result<&'a Json, String> {
    let mut v = v;
    for k in path {
        v = v.get(*k).ok_or_else(|| key_error(k))?;
    }
    Ok(v)
}

fn text_at(v: &Json, path: &[&str]) -> Result<String, String> {
    let v = at(v, path)?;
    v.as_str().map(|s| s.to_string()).ok_or_else(|| format!("TypeError: expected text at {}", path.join(".")))
}

fn int_at(v: &Json, path: &[&str]) -> Result<i64, String> {
    let v = at(v, path)?;
    v.as_i64().ok_or_else(|| format!("TypeError: expected a number at {}", path.join(".")))
}

pub struct Server {
    pub docs: IndexMap<String, Document>,
    stale: IndexSet<String>,             // the open files to check again
    sent: IndexMap<String, Vec<Json>>,   // uri: the diagnostics the editor last had for it
    out: Vec<Json>,
    pub exit_code: i32,                  // until it is asked to shut down
}

struct Under {
    uri: String,
    kind: &'static str,
    text: String,
    start: usize,
    end: usize,
}

impl Default for Server {
    fn default() -> Self {
        Server::new()
    }
}

impl Server {
    pub fn new() -> Server {
        Server { docs: IndexMap::new(), stale: IndexSet::new(), sent: IndexMap::new(), out: vec![], exit_code: 1 }
    }

    // ---- the protocol

    /// What to send back for one message from the editor. With `more` waiting to be read,
    /// checking is left until they have been.
    pub fn handle(&mut self, message: &Json, more: bool) -> Vec<Json> {
        self.out = vec![];
        let method = message.get("method").and_then(|m| m.as_str()).unwrap_or("").to_string();
        let params = match message.get("params") {
            Some(p) if !p.is_null() => p.clone(),
            _ => json!({}),
        };
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.dispatch(&method, &params)));
        let known = !matches!(run, Ok(None));
        let reply: Result<Json, (i64, String)> = match run {
            Ok(Some(Ok(v))) => Ok(v),
            Ok(Some(Err(e))) => Err((-32603, e)),
            Ok(None) => Err((-32601, format!("{} is not something this server does", method))),
            Err(p) => Err((-32603, format!("Error: {}", panic_text(&p)))),
        };
        if let Some(id) = message.get("id") {
            let mut m = Map::new();
            m.insert("jsonrpc".into(), json!("2.0"));
            m.insert("id".into(), id.clone());
            match &reply {
                Ok(v) => m.insert("result".into(), v.clone()),
                Err((code, text)) => m.insert("error".into(), json!({"code": code, "message": text})),
            };
            self.out.push(Json::Object(m));
        } else if let (true, Err((_, text))) = (known, &reply) {
            self.notify("window/logMessage", json!({"type": 1, "message": format!("{}: {}", method, text)}));
        }
        if !more {
            self.settle();
        }
        std::mem::take(&mut self.out)
    }

    /// The answer to a method this server knows; None for one it does not.
    fn dispatch(&mut self, method: &str, params: &Json) -> Option<Answer> {
        Some(match method {
            "initialize" => Ok(self.initialize()),
            "shutdown" => {
                self.exit_code = 0;
                Ok(Json::Null)
            }
            "textDocument/didOpen" => self.opened(params),
            "textDocument/didChange" => self.changed(params),
            "textDocument/didSave" => {
                // files that are not open may have changed where they are saved
                let all: Vec<String> = self.docs.keys().cloned().collect();
                self.stale.extend(all);
                Ok(Json::Null)
            }
            "textDocument/didClose" => self.closed(params),
            "textDocument/hover" => self.hover(params),
            "textDocument/definition" => self.definition(params),
            "textDocument/documentLink" => self.links(params),
            "textDocument/documentSymbol" => self.symbols(params),
            "textDocument/completion" => Ok(self.completion(params)),
            _ => return None,
        })
    }

    fn notify(&mut self, method: &str, params: Json) {
        self.out.push(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    fn initialize(&self) -> Json {
        json!({"capabilities": {
                   "textDocumentSync": {"openClose": true, "change": 1, "save": true},
                   "hoverProvider": true,
                   "definitionProvider": true,
                   "documentSymbolProvider": true,
                   "documentLinkProvider": {"resolveProvider": false},
                   "completionProvider": {}},
               "serverInfo": {"name": "bracton", "version": crate::VERSION}})
    }

    // ---- documents

    fn opened(&mut self, params: &Json) -> Answer {
        let uri = text_at(params, &["textDocument", "uri"])?;
        let text = text_at(params, &["textDocument", "text"])?;
        let doc = Document {
            uri: uri.clone(), path: fs::resolve(&path_of(&uri)), text, program: None, reads: None,
            rules: HashMap::new(), found: vec![],
        };
        let (saved, path) = (doc.as_saved(), doc.path.clone());
        self.docs.insert(uri.clone(), doc);
        self.stale.insert(uri);
        if !saved {
            self.touched(&path);
        }
        Ok(Json::Null)
    }

    fn changed(&mut self, params: &Json) -> Answer {
        let uri = text_at(params, &["textDocument", "uri"])?;
        let last = params.get("contentChanges").and_then(|c| c.as_array()).and_then(|c| c.last()).cloned();
        if let (Some(doc), Some(last)) = (self.docs.get_mut(&uri), last) {
            doc.text = text_at(&last, &["text"])?; // the whole text is sent each time
            let path = doc.path.clone();
            self.touched(&path);
        }
        Ok(Json::Null)
    }

    fn closed(&mut self, params: &Json) -> Answer {
        let uri = text_at(params, &["textDocument", "uri"])?;
        if let Some(doc) = self.docs.shift_remove(&uri) {
            if !doc.as_saved() {
                self.touched(&doc.path); // what read its unsaved text now reads what is saved
            }
        }
        Ok(Json::Null)
    }

    /// A file's text changed: the open files that read it, or were refused, are to be checked.
    fn touched(&mut self, path: &Path) {
        let hit: Vec<String> = self.docs.values()
            .filter(|d| d.reads.as_ref().map(|r| r.contains(path)).unwrap_or(true)).map(|d| d.uri.clone()).collect();
        self.stale.extend(hit);
    }

    /// Check what is stale, and tell the editor of each file what is newly so of it.
    fn settle(&mut self) {
        let stale: Vec<String> = self.stale.iter().filter(|u| self.docs.contains_key(*u)).cloned().collect();
        for uri in stale {
            let found = self.diagnose(&uri);
            self.docs[&uri].found = found;
        }
        self.stale.clear();
        let mut now: IndexMap<String, Vec<Json>> = self.docs.keys().map(|u| (u.clone(), vec![])).collect();
        for doc in self.docs.values() {
            for (uri, diagnostic) in &doc.found {
                let list = now.entry(uri.clone()).or_default();
                if !list.contains(diagnostic) {
                    list.push(diagnostic.clone());
                }
            }
        }
        let uris: BTreeSet<String> = now.keys().chain(self.sent.keys()).cloned().collect();
        for uri in uris {
            let empty = vec![];
            let current = now.get(&uri).unwrap_or(&empty);
            if self.sent.get(&uri) != Some(current) {
                let params = json!({"uri": uri, "diagnostics": current});
                self.notify("textDocument/publishDiagnostics", params);
            }
        }
        self.sent = now;
    }

    /// (uri, diagnostic) for everything wrong with the program this file makes.
    fn diagnose(&mut self, uri: &str) -> Vec<(String, Json)> {
        let open: IndexMap<PathBuf, String> = self.docs.values().map(|d| (d.path.clone(), d.text.clone())).collect();
        let path = self.docs[uri].path.clone();
        self.docs[uri].reads = None;
        let program = match lang::load(&path, Some(&open)) {
            Ok(p) => Rc::new(p),
            Err(e) => {
                let place = e.where_.clone().filter(|w| w.in_file());
                return vec![self.diagnostic(uri, place.as_ref(), &e.text, ERROR)];
            }
        };
        let mut rules: HashMap<Rc<str>, Vec<usize>> = HashMap::new();
        for (i, r) in program.rules.iter().enumerate() {
            rules.entry(r.label.clone()).or_default().push(i);
        }
        {
            let doc = &mut self.docs[uri];
            doc.program = Some(program.clone());
            doc.reads = Some(program.sources.iter().filter_map(|s| s.path.clone()).collect());
            doc.rules = rules;
        }
        let mut said: Vec<(Option<Where>, String)> =
            program.warnings.iter().map(|w| (w.place.clone(), w.text.clone())).collect();
        said.extend(unborne(&program, &path));
        let kind = program.main().kind.clone();
        if kind == "ledger" || kind == "case" {
            let p = program.clone();
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                let mut model = Model::new(p, None, Suppose::new());
                let warned: Vec<(Option<Where>, String)> =
                    model.warnings.iter().map(|w| (w.place.clone(), w.text.clone())).collect();
                let missed = if kind == "case" { unmet(&mut model) } else { vec![] };
                (warned, missed)
            }));
            match run {
                Ok((warned, missed)) => {
                    said.extend(warned);
                    said.extend(missed);
                }
                Err(p) => said.push((None, format!("could not be worked out: {}", panic_text(&p)))),
            }
        }
        said.iter().map(|(place, text)| self.diagnostic(uri, place.as_ref(), text, WARNING)).collect()
    }

    /// A message at its place, or at the top of this file if it has none.
    fn diagnostic(&self, uri: &str, place: Option<&Where>, text: &str, severity: i64) -> (String, Json) {
        let (target, line_no, path) = match place.and_then(|w| w.path.as_ref().map(|p| (w, p))) {
            Some((w, p)) => (self.open_at(p), w.line as i64 - 1, Some(p.as_ref().clone())),
            None => (self.docs.get(uri), 0, None),
        };
        let (uri, line) = match target {
            Some(d) => (d.uri.clone(), d.line(line_no)),
            None => (as_uri(path.as_ref().unwrap()), String::new()),
        };
        let start = line.chars().count() - text::lstrip(&line).chars().count();
        let end = text::rstrip(&line).chars().count();
        let mut rng = span(line_no.max(0) as usize, &line, start, end);
        if target.is_none() {
            rng["end"]["character"] = json!(10_000); // the line's length is the editor's to know
        }
        (uri, json!({"range": rng, "severity": severity, "source": "bracton", "message": text}))
    }

    fn open_at(&self, path: &Path) -> Option<&Document> {
        self.docs.values().find(|d| d.path == path)
    }

    fn uri_of(&self, path: &Path) -> String {
        self.open_at(path).map(|d| d.uri.clone()).unwrap_or_else(|| as_uri(path))
    }

    // ---- what is under the cursor

    /// The open file a request is about, if it has been read at least once.
    fn doc_of(&self, params: &Json) -> Result<Option<&Document>, String> {
        let uri = text_at(params, &["textDocument", "uri"])?;
        Ok(self.docs.get(&uri).filter(|d| d.program.is_some()))
    }

    /// What a request's position is on: a rule's label, the file after `use`, or a name.
    fn under(&self, params: &Json) -> Result<Option<Under>, String> {
        let Some(doc) = self.doc_of(params)? else { return Ok(None) };
        let line = doc.line(int_at(params, &["position", "line"])?);
        let at = from_utf16(&line, int_at(params, &["position", "character"])?);
        for (kind, text, start, end) in labels(&line) {
            if start <= at && at <= end {
                return Ok(Some(Under { uri: doc.uri.clone(), kind, text, start, end }));
            }
        }
        let chars: Vec<char> = line.chars().collect();
        let (mut start, mut end) = (at, at);
        while start > 0 && start <= chars.len() && names::continues_name(chars[start - 1]) {
            start -= 1;
        }
        while end < chars.len() && names::continues_name(chars[end]) {
            end += 1;
        }
        if start == end || start >= chars.len() || !names::starts_name(chars[start]) {
            return Ok(None);
        }
        let text = names::normal(&char_slice(&line, start, end));
        Ok(Some(Under { uri: doc.uri.clone(), kind: "name", text, start, end }))
    }

    /// The rules a label written in this file means.
    fn rules_labelled<'a>(&self, doc: &'a Document, label: &str) -> Vec<&'a Rule> {
        let program = doc.program.as_ref().unwrap();
        let Some(source) = program.sources.iter().find(|s| s.path.as_deref() == Some(doc.path.as_path())) else {
            return vec![];
        };
        let key = lang::qualify(&names::normal(label), source);
        doc.rules.get(&key).map(|rs| rs.iter().map(|&i| &program.rules[i]).collect()).unwrap_or_default()
    }

    /// The file a `use` means, from what is written after it.
    fn used(&self, doc: &Document, text: &str) -> Option<PathBuf> {
        if text.starts_with('"') {
            let dir = doc.path.parent().unwrap_or(Path::new("/"));
            return Some(fs::resolve(&dir.join(text.trim_matches('"'))));
        }
        let parts = project::parts_of(text)?;
        let root = project::find_root(doc.path.parent()?)?;
        Some(project::file(&root, &parts))
    }

    fn hover(&self, params: &Json) -> Answer {
        if let Some(doc) = self.doc_of(params)? {
            let program = doc.program.as_ref().unwrap();
            if let Some((c, start, end)) = self.cite_under(doc, program, params)? {
                let Some(place) = program.cite_place(c) else { return Ok(Json::Null) };
                let mut parts = vec![format!("**{}**", place.written())];
                let url = place.url();
                if !url.is_empty() {
                    parts[0] = format!("[{}]({})", parts[0], url);
                }
                if let Some(text) = program.main().root.as_ref().and_then(|root| cite::provision(&place, root)) {
                    parts.push(text);
                }
                let line_no = int_at(params, &["position", "line"])?;
                return Ok(json!({"contents": {"kind": "markdown", "value": parts.join("\n\n")},
                                 "range": span(line_no.max(0) as usize, &doc.line(line_no), start, end)}));
            }
        }
        let Some(u) = self.under(params)? else { return Ok(Json::Null) };
        let doc = &self.docs[&u.uri];
        let program = doc.program.as_ref().unwrap();
        let mut parts: Vec<String> = vec![];
        if u.kind == "label" {
            if let Some(r) = self.rules_labelled(doc, &u.text).first() {
                parts.push(format!("**rule** `{}`", r.label));
                if !r.gloss.is_empty() {
                    parts.push(format!("“{}”", r.gloss));
                }
                let url = r.url(program);
                if !url.is_empty() {
                    parts.push(format!("[Where it is published]({})", url));
                }
                for c in &r.cites {
                    let url = c.url(program);
                    if !c.words.is_empty() && !url.is_empty() {
                        parts.push(format!("[“{}”]({})", c.words, url));
                    }
                }
                parts.push(format!("*{}*", r.where_));
            }
        } else if u.kind == "use" {
            if let Some(path) = self.used(doc, &u.text) {
                if let Some(source) = program.sources.iter().find(|s| s.path.as_deref() == Some(path.as_path())) {
                    parts = vec![format!("**{}** `{}`", source.kind, source.name), source.title.clone(),
                                 format!("*{}*", path.display())];
                }
            }
        } else {
            if let Some((kind, decl)) = declared(program, &u.text) {
                let gloss = if kind == "judgment" { &decl.question } else { &decl.gloss };
                parts.push(format!("```bracton\n{}\n```", signature(kind, decl)));
                if !gloss.is_empty() {
                    parts.push(gloss.clone());
                }
                let cited: Vec<String> = decl.cites.iter().filter_map(|c| {
                    let place = program.cite_place(c)?;
                    let url = c.url(program);
                    Some(if url.is_empty() { place.written() } else { format!("[{}]({})", place.written(), url) })
                }).collect();
                if !cited.is_empty() {
                    parts.push(cited.join(", "));
                }
                if !decl.defined_in.is_empty() {
                    parts.push(format!("stands in for {}, not encoded yet", decl.defined_in));
                }
                parts.push(format!("*{}*", decl.where_));
            }
            let rules = concluding(program, &u.text);
            if !rules.is_empty() {
                let shown: Vec<String> = rules.iter().take(6).map(|r| format!("`{}`", r.label)).collect();
                parts.push(format!("concluded by {}{}", shown.join(", "), if rules.len() > 6 { ", …" } else { "" }));
            }
            if parts.is_empty() && crate::values::function_arity(&u.text).is_some() {
                parts = vec![format!("**function** `{}`", u.text)];
            }
        }
        if parts.is_empty() {
            return Ok(Json::Null);
        }
        let line_no = int_at(params, &["position", "line"])?;
        Ok(json!({"contents": {"kind": "markdown", "value": parts.join("\n\n")},
                  "range": span(line_no.max(0) as usize, &doc.line(line_no), u.start, u.end)}))
    }

    fn definition(&self, params: &Json) -> Answer {
        let Some(u) = self.under(params)? else { return Ok(json!([])) };
        let doc = &self.docs[&u.uri];
        let program = doc.program.as_ref().unwrap();
        if u.kind == "use" {
            return Ok(match self.used(doc, &u.text) {
                Some(path) if fs::exists(&path) => json!([point(&self.uri_of(&path), 0)]),
                _ => json!([]),
            });
        }
        let wheres: Vec<&Where> = if u.kind == "label" {
            self.rules_labelled(doc, &u.text).iter().map(|r| &r.where_).collect()
        } else {
            match declared(program, &u.text) {
                Some((_, decl)) => vec![&decl.where_],
                None => concluding(program, &u.text).iter().map(|r| &r.where_).collect(),
            }
        };
        let mut seen: Vec<&Where> = vec![];
        for w in wheres {
            if !seen.contains(&w) {
                seen.push(w);
            }
        }
        Ok(Json::Array(seen.into_iter().filter_map(|w| {
            w.path.as_ref().map(|p| point(&self.uri_of(p), w.line.saturating_sub(1)))
        }).collect()))
    }

    /// Each line's cites in this file, in the order written, those with no address too, to pair
    /// with what follows each `cites` on it; a table's cites are each row's, and are counted once.
    fn cites_of<'a>(&self, doc: &Document, program: &'a lang::Program) -> HashMap<usize, IndexMap<(String, String, String), &'a lang::Cite>> {
        let mut cites: HashMap<usize, IndexMap<(String, String, String), &lang::Cite>> = HashMap::new();
        for c in program.all_cites() {
            if c.where_.path.as_deref().map(|p| p.as_path()) == Some(doc.path.as_path()) {
                let key = (c.document.clone(), c.place.clone(), c.words.clone());
                cites.entry(c.where_.line.saturating_sub(1)).or_default().entry(key).or_insert(c);
            }
        }
        cites
    }

    /// The cite a request's position is on, and its span.
    fn cite_under<'a>(&self, doc: &Document, program: &'a lang::Program, params: &Json) -> Result<Option<(&'a lang::Cite, usize, usize)>, String> {
        let line_no = int_at(params, &["position", "line"])?;
        let line = doc.line(line_no);
        let at = from_utf16(&line, int_at(params, &["position", "character"])?);
        let cites = self.cites_of(doc, program);
        let Some(found) = cites.get(&(line_no.max(0) as usize)) else { return Ok(None) };
        Ok(cited(&line).into_iter().zip(found.values()).find(|((start, end), _)| *start <= at && at <= *end)
            .map(|((start, end), c)| (*c, start, end)))
    }

    /// Each rule's label, as a link to where the law it encodes is published; each `use`, to its file.
    fn links(&self, params: &Json) -> Answer {
        let Some(doc) = self.doc_of(params)? else { return Ok(json!([])) };
        let program = doc.program.as_ref().unwrap();
        let mut out = vec![];
        let cites = self.cites_of(doc, program);
        for (n, line) in doc.lines().into_iter().enumerate() {
            if let Some(found) = cites.get(&n) {
                for ((start, end), c) in cited(line).into_iter().zip(found.values()) {
                    let target = c.url(program);
                    if !target.is_empty() {
                        out.push(json!({"range": span(n, line, start, end), "target": target}));
                    }
                }
            }
            if line.chars().next().map(text::is_space).unwrap_or(false) {
                continue;
            }
            for (kind, text, start, end) in labels(line) {
                let target = if kind == "use" {
                    self.used(doc, &text).filter(|p| fs::exists(p)).map(|p| self.uri_of(&p))
                } else {
                    self.rules_labelled(doc, &text).iter().map(|r| r.url(program)).find(|u| !u.is_empty())
                };
                if let Some(target) = target {
                    out.push(json!({"range": span(n, line, start, end), "target": target}));
                }
            }
        }
        Ok(Json::Array(out))
    }

    fn symbols(&self, params: &Json) -> Answer {
        let uri = text_at(params, &["textDocument", "uri"])?;
        let lines: Vec<&str> = self.docs.get(&uri).map(|d| d.lines()).unwrap_or_default();
        let blank = |l: &str| text::strip(lang::strip_comment(l)).is_empty();
        static QUOTED: OnceLock<Regex> = OnceLock::new();
        let quoted = QUOTED.get_or_init(|| Regex::new(r#""([^"]*)""#).unwrap());
        let mut out = vec![];
        for (n, raw) in lines.iter().enumerate() {
            let line = lang::strip_comment(raw);
            let Some(m) = head().captures(line) else { continue };
            let mut last = n;
            for (k, l) in lines.iter().enumerate().skip(n + 1) {
                // the block runs to the last indented line
                if l.chars().next().map(text::is_space).unwrap_or(false) && !blank(l) {
                    last = k;
                } else if !blank(l) {
                    break;
                }
            }
            let name = m.name("label").or_else(|| m.name("pred")).unwrap();
            let kind = lang::word(line);
            let detail = quoted.captures(line).map(|g| g[1].to_string()).unwrap_or_else(|| kind.to_string());
            out.push(json!({"name": name.as_str(), "kind": symbol_kind(kind), "detail": detail,
                "range": {"start": {"line": n, "character": 0},
                          "end": {"line": last, "character": to_utf16(lines[last], lines[last].chars().count())}},
                "selectionRange": span(n, raw, chars_to(line, name.start()), chars_to(line, name.end()))}));
        }
        Ok(Json::Array(out))
    }

    fn completion(&self, params: &Json) -> Json {
        let mut items: IndexMap<String, Json> = IndexMap::new();
        if let Ok(Some(doc)) = self.doc_of(params) {
            let program = doc.program.as_ref().unwrap();
            let mut all: IndexMap<Rc<str>, (&str, &Decl)> = IndexMap::new();
            for (kind, table) in [("fact", &program.facts), ("term", &program.terms), ("judgment", &program.judgments)] {
                for (pred, decl) in table {
                    all.insert(pred.clone(), (kind, decl));
                }
            }
            for (pred, (kind, decl)) in all {
                items.insert(pred.to_string(), json!({"label": &*pred, "kind": FUNCTION, "detail": signature(kind, decl)}));
            }
            for r in &program.rules {
                let pred = r.key.pred.to_string();
                items.entry(pred.clone()).or_insert_with(|| json!({"label": pred, "kind": FUNCTION, "detail": "concluded by a rule"}));
            }
        }
        for (f, _) in crate::values::FUNCTIONS {
            items.entry(f.to_string()).or_insert_with(|| json!({"label": f, "kind": FUNCTION, "detail": "function"}));
        }
        let words: BTreeSet<&str> = lang::RESERVED.iter().copied().chain(lang::AGGREGATES)
            .chain(crate::types::KINDS.iter().map(|(k, _)| *k)).collect();
        for w in words {
            items.entry(w.to_string()).or_insert_with(|| json!({"label": w, "kind": KEYWORD}));
        }
        Json::Array(items.into_values().collect())
    }
}

fn panic_text(p: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "an internal error".into()
    }
}

// ---------------------------------------------------------------- the wire

/// The next message from a stream: None once there are no more.
pub fn read_message(reader: &mut dyn BufRead) -> Option<Json> {
    loop {
        let mut length: Option<usize> = None;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                if name.trim().eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().ok();
                }
            }
        }
        let length = length?;
        let mut body = vec![0u8; length];
        reader.read_exact(&mut body).ok()?;
        if let Ok(m) = serde_json::from_slice(&body) {
            return Some(m);
        }
    }
}

pub fn write_message(stream: &mut dyn Write, message: &Json) {
    let body = message.to_string();
    let _ = write!(stream, "Content-Length: {}\r\n\r\n{}", body.len(), body);
    let _ = stream.flush();
}

/// Serve until told to exit, or until there is nothing more to read. A change with more behind
/// it is not checked until they have been read.
pub fn run() -> i32 {
    let (send, receive) = mpsc::channel::<Json>();
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut reader = BufReader::new(stdin.lock());
        while let Some(m) = read_message(&mut reader) {
            if send.send(m).is_err() {
                break;
            }
        }
    });
    let mut server = Server::new();
    let stdout = std::io::stdout();
    let mut waiting: Option<Json> = None;
    loop {
        let message = match waiting.take() {
            Some(m) => m,
            None => match receive.recv() {
                Ok(m) => m,
                Err(_) => return server.exit_code,
            },
        };
        if message.get("method").and_then(|m| m.as_str()) == Some("exit") {
            return server.exit_code;
        }
        waiting = receive.try_recv().ok();
        let replies = server.handle(&message, waiting.is_some());
        let mut out = stdout.lock();
        for reply in replies {
            write_message(&mut out, &reply);
        }
    }
}

/// What the text the project keeps does not bear out of the cites of a file: a subdivision or a
/// section it does not have, or words it has elsewhere in the section. Words it does not have at
/// all are left to `bracton check`: most are in tables and notes the text does not keep.
fn unborne(program: &Program, path: &Path) -> Vec<(Option<Where>, String)> {
    program.check_cites().into_iter()
        .filter(|(c, f, _)| c.where_.path.as_deref().map(|p| p.as_path()) == Some(path)
            && matches!(f, cite::Found::NoSubdivision | cite::Found::NoSection | cite::Found::Elsewhere))
        .map(|(c, _, text)| (Some(c.where_.clone()), text)).collect()
}
