//! The generic interface: what it is told, what it may write, and who may ask.

mod common;

use bracton::serve;
use common::*;
use serde_json::{json, Value as Json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

/// The unanswered ledger, read from outside the project.
fn unanswered() -> String {
    std::fs::read_to_string(ana().join("unanswered.brac")).unwrap()
        .replace("use examples.ana.contract", &format!("use \"{}/contract.brac\"", ana().display()))
}

fn question() -> Json {
    json!({"kind": "answer", "pred": "exempt_capacity", "args": ["acme", "ana", "computer_employee"],
           "answer": "no", "on": "2026-11-09", "by": "payroll_officer", "for": "acme",
           "because": "looks after the till, not the software"})
}

/// The question, with these instead.
fn question_with(changes: Json) -> Json {
    let mut q = question();
    for (k, v) in changes.as_object().unwrap() {
        q[k] = v.clone();
    }
    q
}

/// A ledger of its own: the unanswered one.
struct Ledger {
    _files: Files, // kept until the test is done
    path: PathBuf,
}

impl Ledger {
    fn new() -> Ledger {
        let files = Files::new();
        let path = files.write("unanswered.brac", &unanswered());
        Ledger { _files: files, path }
    }

    fn refused(&self, data: Json, saying: &str) {
        let before = std::fs::read_to_string(&self.path).unwrap();
        match serve::record(&self.path, &data) {
            Ok(text) => panic!("not refused, expected {:?}: {}", saying, text),
            Err(e) => assert!(regex::Regex::new(saying).unwrap().is_match(&e.0), "{:?} does not say {:?}", e.0, saying),
        }
        assert_eq!(std::fs::read_to_string(&self.path).unwrap(), before);
    }
}

fn hours(value: &str, who: &str, week: &str) -> Json {
    json!({"kind": "event", "pred": "hours", "args": ["acme", "ana", week], "value": value,
           "on": "2026-11-15", "attested": [{"who": who, "via": "time clock"}]})
}

fn hours_of(value: &str) -> Json {
    hours(value, "acme", "2026-11-09")
}

fn find<'a>(items: &'a Json, pred: &str) -> &'a Json {
    items.as_array().unwrap().iter().find(|f| f["pred"] == pred).unwrap()
}

#[test]
fn what_the_page_is_told() {
    deep(|| {
        let l = Ledger::new();
        let s = serve::snapshot(&l.path, None);
        assert_eq!(s["kind"], json!("ledger"));
        let obligations = s["obligations"].as_array().unwrap();
        assert!(!obligations.is_empty() && obligations[0]["decided"] == json!(false));
        let asked: Vec<(&Json, &Json)> = s["questions"]["open"].as_array().unwrap().iter()
            .map(|q| (&q["pred"], &q["args"])).collect();
        assert!(asked.contains(&(&json!("exempt_capacity"), &json!(["acme", "ana", "computer_employee"]))), "{:?}", asked);
        let hours = find(&s["declarations"]["facts"], "hours");
        let kinds: Vec<&Json> = hours["args"].as_array().unwrap().iter().map(|a| &a["type"]["kind"]).collect();
        assert_eq!(kinds, [&json!("party"), &json!("party"), &json!("date")]);
        assert_eq!(hours["attesters"], json!([{"arg": 0}, {"arg": 1}]));
        let rate = find(&s["declarations"]["facts"], "hourly_rate_of");
        assert_eq!(rate["value"]["type"], json!({"kind": "unit", "text": "USD", "unit": "USD", "sign": "$"}));
    })
}

#[test]
fn recording_an_event() {
    deep(|| {
        let l = Ledger::new();
        let text = serve::record(&l.path, &hours_of("41")).unwrap_or_else(|e| panic!("{}", e));
        assert!(text.contains("event hours(acme, ana, 2026-11-09) = 41 on 2026-11-15"), "{}", text);
        let keys: Vec<Json> = serve::snapshot(&l.path, None)["obligations"].as_array().unwrap().iter()
            .map(|o| o["key"].clone()).collect();
        assert!(keys.contains(&json!(["acme", "ana", "wages", "2026-11-09"])), "{:?}", keys);
    })
}

#[test]
fn answering_a_question() {
    deep(|| {
        let l = Ledger::new();
        for capacity in ["computer_employee", "outside_sales", "teacher", "lawyer_or_doctor"] {
            serve::record(&l.path, &question_with(json!({"args": ["acme", "ana", capacity]}))).unwrap_or_else(|e| panic!("{}", e));
        }
        let first = serve::snapshot(&l.path, None)["obligations"][0].clone();
        assert_eq!((&first["decided"], &first["amount"]), (&json!(true), &json!("$1,470.00")));
    })
}

#[test]
fn what_is_refused() {
    deep(|| {
        let l = Ledger::new();
        l.refused(hours_of("$41"), r"H is a number, not \$41.00");
        l.refused(hours("41", "acme", "soon"), "Week is a date, not soon");
        l.refused(hours_of("41 on 2026-01-01 attested by ana\nevent x"), "is not one value");
        l.refused(hours_of("41 # a comment"), "is not one value");
        l.refused(hours("41", "irs", "2026-11-09"), "irs cannot attest it");
        l.refused(question_with(json!({"for": "ana"})), "ignored");
        l.refused(question_with(json!({"because": "he said \"no\""})), "double quote");
        l.refused(question_with(json!({"on": "yesterday"})), "not a date");
        l.refused(json!({"kind": "event", "pred": "nothing", "args": [], "on": "2026-01-01",
                         "attested": [{"who": "acme"}]}), "nothing declares");
    })
}

// ---- the server

const TOKEN: &str = "a-token-for-testing";

/// A server for a ledger of its own, on a port of its own, answering in a thread.
struct Server {
    _ledger: Ledger, // kept until the test is done
    port: u16,
}

impl Server {
    fn new() -> Server {
        let ledger = Ledger::new();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let handler = serve::Handler::new(&ledger.path, TOKEN, port);
        // with room for the interpreter, as the command gives it
        std::thread::Builder::new().stack_size(bracton::threads::STACK).spawn(move || handler.run(listener)).unwrap();
        Server { _ledger: ledger, port }
    }

    /// The status and body of the answer to one request.
    fn request(&self, method: &str, url: &str, body: Option<&Json>, host: Option<&str>, token: bool) -> (u16, Vec<u8>) {
        let mut c = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        let mut head = format!("{} {} HTTP/1.0\r\nHost: {}\r\n", method, url,
                               host.map(String::from).unwrap_or_else(|| format!("127.0.0.1:{}", self.port)));
        if token {
            head.push_str(&format!("X-Bracton-Token: {}\r\n", TOKEN));
        }
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        if !body.is_empty() {
            head.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len()));
        }
        head.push_str("\r\n");
        c.write_all(head.as_bytes()).unwrap();
        c.write_all(body.as_bytes()).unwrap();
        let mut answer = vec![];
        c.read_to_end(&mut answer).unwrap();
        let split = answer.windows(4).position(|w| w == b"\r\n\r\n").expect("no end to the headers");
        let status_line = String::from_utf8_lossy(&answer[..split]).lines().next().unwrap().to_string();
        let status = status_line.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, answer[split + 4..].to_vec())
    }

    fn get(&self, url: &str) -> (u16, Vec<u8>) {
        self.request("GET", url, None, None, true)
    }
}

fn error_of(data: &[u8]) -> String {
    let answer: Json = serde_json::from_slice(data).unwrap();
    answer["error"].as_str().unwrap().to_string()
}

#[test]
fn the_page_carries_its_token() {
    deep(|| {
        let s = Server::new();
        let (status, page) = s.request("GET", "/", None, None, false);
        assert_eq!(status, 200);
        assert!(String::from_utf8_lossy(&page).contains(TOKEN));
    })
}

#[test]
fn only_with_the_token_and_from_this_machine() {
    deep(|| {
        let s = Server::new();
        assert_eq!(s.request("GET", "/api/state", None, None, false).0, 403);
        assert_eq!(s.request("GET", "/api/state", None, Some("evil.example"), true).0, 403);
        assert_eq!(s.request("GET", "/", None, Some("evil.example"), false).0, 403);
        assert_eq!(s.request("POST", "/api/record", Some(&question()), None, false).0, 403);
    })
}

#[test]
fn state_and_record() {
    deep(|| {
        let s = Server::new();
        let (status, data) = s.get("/api/state?as_of=2026-11-30");
        assert_eq!(status, 200);
        assert_eq!(serde_json::from_slice::<Json>(&data).unwrap()["as_of"], json!("2026-11-30"));
        let (status, data) = s.request("POST", "/api/record", Some(&question()), None, true);
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&data));
        let (status, data) = s.request("POST", "/api/record", Some(&question_with(json!({"for": "ana"}))), None, true);
        assert_eq!(status, 422);
        assert!(error_of(&data).contains("ignored"));
    })
}
