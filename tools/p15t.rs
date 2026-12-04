//! Copy tables out of IRS Publication 15-T (2026) into CSV.
//!
//!     cargo run --release -p tools --bin p15t -- brackets p15t.pdf > cases/p15t-2026.csv          # sections 2 and 3
//!     cargo run --release -p tools --bin p15t -- manual   p15t.pdf > cases/p15t-2026-manual.csv   # section 4
//!
//! Needs pdftotext. Every line with figures must parse, and the ranges of each table must join up
//! from $0, so a dropped or misread row stops it.

use indexmap::IndexMap;
use regex::Regex;
use std::process::Command;

const NEW: [&str; 6] = ["joint:standard", "joint:checkbox", "head:standard", "head:checkbox", "single:standard", "single:checkbox"];
const OLD: usize = 11;

fn fail(text: String) -> ! {
    eprintln!("{}", text);
    std::process::exit(1)
}

fn page(pdf: &str, n: u32) -> String {
    let out = Command::new("pdftotext").args(["-layout", "-f", &n.to_string(), "-l", &n.to_string(), pdf, "-"]).output()
        .unwrap_or_else(|e| fail(format!("pdftotext: {}", e)));
    if !out.status.success() {
        fail(format!("pdftotext: {}", String::from_utf8_lossy(&out.stderr)));
    }
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn float(s: &str) -> f64 {
    s.parse().unwrap_or_else(|_| fail(format!("could not convert string to float: {}", bracton::text::repr(s))))
}

fn frequency(text: &str) -> String {
    Regex::new(r"(\w+) Payroll Period").unwrap().captures(text).map(|c| c[1].to_lowercase())
        .unwrap_or_else(|| fail("no payroll period on the page".into()))
}

fn brackets(pdf: &str) {
    let money = Regex::new(r"\$([\d,]+(?:\.\d+)?)").unwrap();
    let mut tables: IndexMap<(String, String, String), Vec<Vec<String>>> = IndexMap::new();
    for n in (14..28).chain(29..57) {
        let text = page(pdf, n);
        let form = if n < 28 { "new" } else { "old" };
        let frequency = frequency(&text);
        let marital = if form == "old" {
            Regex::new(r"(MARRIED|SINGLE) Persons").unwrap().captures(&text).map(|c| c[1].to_lowercase())
                .unwrap_or_else(|| fail(format!("page {}: no marital status", n)))
        } else {
            "-".to_string()
        };
        let width = 2 + if form == "new" { NEW.len() } else { OLD };
        for line in bracton::text::splitlines(&text) {
            let found: Vec<String> = money.captures_iter(line).map(|c| c[1].replace(',', "")).collect();
            if found.is_empty() {
                continue;
            }
            if found.len() != width {
                fail(format!("page {}: cannot read: {}", n, line));
            }
            tables.entry((form.to_string(), frequency.clone(), marital.clone())).or_default().push(found);
        }
    }
    println!("form,frequency,marital,at_least,less_than,amounts");
    for (key, rows) in &tables {
        let mut edge = "0".to_string();
        for row in rows {
            if float(&row[0]) != float(&edge) {
                fail(format!("('{}', '{}', '{}'): {} does not follow {}", key.0, key.1, key.2, row[0], edge));
            }
            edge = row[1].clone();
            println!("{},{},{},{},{},{}", key.0, key.1, key.2, row[0], row[1], row[2..].join(" "));
        }
    }
}

fn manual(pdf: &str) {
    let figure = Regex::new(r"\$[\d,]+(?:\.\d+)?|\d+%").unwrap();
    let mut tables: IndexMap<(String, String, String), Vec<[String; 4]>> = IndexMap::new();
    for n in 58..63 {
        let text = page(pdf, n);
        let frequency = frequency(&text);
        let mut status: Option<&str> = None;
        for line in bracton::text::splitlines(&text) {
            for (name, code) in [("Married Filing Jointly", "joint"), ("Head of Household", "head"),
                                 ("Single or Married Filing Separately", "single")] {
                if line.matches(name).count() == 2 {
                    status = Some(code);
                }
            }
            let found: Vec<&str> = figure.find_iter(line).map(|m| m.as_str()).collect();
            if found.is_empty() {
                continue;
            }
            let Some(status) = status.filter(|_| found.len() == 8 || found.len() == 10) else {
                fail(format!("page {}: cannot read: {}", n, line))
            };
            let half = found.len() / 2;
            for (schedule, f) in [("standard", &found[..half]), ("checkbox", &found[half..])] {
                let f: Vec<String> = f.iter().map(|x| x.trim_matches(['$', '%']).replace(',', "")).collect();
                let (at_least, less_than) = if half == 5 { (f[0].clone(), f[1].clone()) } else { (f[0].clone(), String::new()) };
                let (base, rate, over) = (&f[f.len() - 3], &f[f.len() - 2], &f[f.len() - 1]);
                if *over != at_least {
                    fail(format!("page {}: columns A and E differ: {}", n, line));
                }
                tables.entry((frequency.clone(), schedule.to_string(), status.to_string())).or_default()
                    .push([at_least, less_than, base.clone(), rate.clone()]);
            }
        }
    }
    println!("frequency,schedule,status,at_least,less_than,base,rate");
    for (key, rows) in &tables {
        let name = format!("('{}', '{}', '{}')", key.0, key.1, key.2);
        let mut edge = "0".to_string();
        for row in rows {
            if edge.is_empty() || float(&row[0]) != float(&edge) {
                fail(format!("{}: {} does not follow {}", name, row[0], edge));
            }
            edge = row[1].clone();
            println!("{},{},{},{}", key.0, key.1, key.2, row.join(","));
        }
        if !edge.is_empty() {
            fail(format!("{}: no top row", name));
        }
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    match (argv.first().map(|s| s.as_str()), argv.get(1)) {
        (Some("brackets"), Some(pdf)) => brackets(pdf),
        (Some("manual"), Some(pdf)) => manual(pdf),
        _ => fail("usage: p15t brackets|manual p15t.pdf".into()),
    }
}
