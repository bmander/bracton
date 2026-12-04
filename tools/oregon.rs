//! Copy the withholding tables out of Oregon's 150-206-430 (2026) into a CSV.
//!
//!     cargo run --release -p tools --bin oregon -- tables.pdf > cases/oregon-2026.csv
//!
//! Needs pdftotext. Every row must parse and each table's ranges must join up from 0.

use regex::Regex;
use std::process::Command;

const PAGES: [(u32, &str); 5] = [(6, "monthly"), (7, "semimonthly"), (8, "biweekly"), (9, "weekly"), (10, "daily")];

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

fn main() {
    let pdf = std::env::args().nth(1).unwrap_or_else(|| fail("usage: oregon tables.pdf".into()));
    let row = Regex::new(r"^\s*[\d,]+\s+–").unwrap();
    let number = Regex::new(r"[\d,]+").unwrap();
    println!("frequency,at_least,less_than,amounts");
    for (n, frequency) in PAGES {
        let text = page(&pdf, n);
        let mut edge = 0i64;
        for line in bracton::text::splitlines(&text) {
            if !row.is_match(line) {
                continue;
            }
            let found: Vec<i64> = number.find_iter(line).map(|m| m.as_str().replace(',', "").parse().unwrap()).collect();
            if found.len() != 20 {
                fail(format!("page {}: cannot read: {}", n, line));
            }
            if found[0] != edge && (n, found[0]) != (8, 2075) {
                // printed so: 2050-2100, then 2075
                fail(format!("page {}: {} does not follow {}", n, found[0], edge));
            }
            edge = found[1];
            let rest: Vec<String> = found[2..].iter().map(|x| x.to_string()).collect();
            println!("{},{},{},{}", frequency, found[0], found[1], rest.join(" "));
        }
    }
}
