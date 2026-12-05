//! Write rules/currencies.brac from the ISO 4217 list.
//!
//!     cargo run --release -p tools --bin currencies -- list-one.xml
//!
//! list-one.xml is "Current currency & funds code list", published by SIX Financial Information,
//! the maintenance agency for ISO 4217:
//! https://www.six-group.com/dam/download/financial-information/data-center/iso-currrency/lists/list-one.xml

use regex::Regex;
use std::collections::BTreeMap;
use std::path::Path;

/// Signs that name one currency only. $ is the US dollar's, built in; ¥ is both yen and yuan, and
/// many signs are shared, so most currencies are written with their code: 1,470.00 CHF.
fn sign(code: &str) -> Option<&'static str> {
    match code {
        "EUR" => Some("€"),
        "GBP" => Some("£"),
        "INR" => Some("₹"),
        _ => None,
    }
}

/// The text of an element's character data, its entities made characters.
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let name = &rest[1..end];
        let c = match name {
            "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''),
            _ if name.starts_with("#x") => u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32),
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The text of the first element of that name in the entry, if it has one.
fn find_text(entry: &str, tag: &str) -> Option<String> {
    let re = Regex::new(&format!(r"(?s)<{}(?:\s[^>]*)?(?:/>|>(.*?)</{}\s*>)", tag, tag)).unwrap();
    re.captures(entry).map(|c| unescape(c.get(1).map(|m| m.as_str()).unwrap_or("")))
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = argv.first() else {
        eprintln!("usage: currencies list-one.xml");
        std::process::exit(2)
    };
    let xml = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{}: {}", path, e);
        std::process::exit(1)
    });
    let published = Regex::new(r#"<ISO_4217[^>]*\sPblshd="([^"]*)""#).unwrap().captures(&xml)
        .map(|c| unescape(&c[1])).unwrap_or_else(|| "None".into());
    let mut seen: BTreeMap<String, (String, Option<u32>)> = BTreeMap::new();
    let entry_re = Regex::new(r"(?s)<CcyNtry(?:\s[^>]*)?>(.*?)</CcyNtry\s*>").unwrap();
    for entry in entry_re.captures_iter(&xml) {
        let entry = &entry[1];
        let Some(code) = find_text(entry, "Ccy").filter(|c| !c.is_empty()) else { continue };
        if seen.contains_key(&code) {
            continue;
        }
        let minor = find_text(entry, "CcyMnrUnts")
            .filter(|m| !m.is_empty() && m.chars().all(|c| c.is_ascii_digit()))
            .map(|m| m.parse().unwrap());
        seen.insert(code, (find_text(entry, "CcyNm").unwrap_or_else(|| "None".into()), minor));
    }
    let mut lines = vec![
        format!("public currencies \"ISO 4217 currency and funds codes, list one, published {}\"", published),
        String::new(),
        "# Written by tools/currencies.rs from the list SIX publishes as maintenance agency.".into(),
        "# minor is the number of decimal places of the least part. Units with none, such as".into(),
        "# gold, have no least part, and minor() refuses them. USD is built in, written $.".into(),
        String::new(),
    ];
    for (code, (name, minor)) in &seen {
        if code == "USD" {
            continue;
        }
        let mut line = format!("unit {} \"{}\"", code, name);
        if let Some(m) = minor {
            line += &format!(" minor {}", m);
        }
        if let Some(s) = sign(code) {
            line += &format!(" written {}", s);
        }
        lines.push(line);
    }
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("rules").join("currencies.brac");
    std::fs::write(out, lines.join("\n") + "\n").unwrap();
    println!("{} codes", seen.len());
}
