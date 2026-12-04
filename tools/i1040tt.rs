//! Copy the Tax Table and the Earned Income Credit Table out of the Instructions for Form 1040 Tax
//! Tables into CSV, for section 3 and section 32(f).
//!
//!     cargo run --release -p tools --bin i1040tt -- tax i1040tt--2024.pdf 2024 > cases/title26/tax_tables/2024.csv
//!     cargo run --release -p tools --bin i1040tt -- eic i1040tt--2024.pdf 2024 > cases/title26/eic_tables/2024.csv
//!
//! Needs pdftotext. Each table's lines must join up from its first to its last, every column of
//! every line must be read, and every mark in the EIC table must have its note on the page, so a
//! dropped or misread line stops it.

use fancy_regex::Regex;
use std::collections::BTreeMap;
use std::process::Command;

const NUMBER: &str = r"\d{1,3}(?:,\d{3})*";

fn fail(text: String) -> ! {
    eprintln!("{}", text);
    std::process::exit(1)
}

/// What can be in a column: a number, or `*` and the like, marking a note.
fn cell_re() -> Regex {
    // not an amount in the prose
    Regex::new(&format!(r"(?<![\d,*$\-]){}(?![\d,])|\*+", NUMBER)).unwrap()
}

fn text(pdf: &str) -> String {
    let out = Command::new("pdftotext").args(["-layout", pdf, "-"]).output()
        .unwrap_or_else(|e| fail(format!("pdftotext: {}", e)));
    if !out.status.success() {
        fail(format!("pdftotext: {}", String::from_utf8_lossy(&out.stderr)));
    }
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn number(s: &str) -> i64 {
    s.replace(',', "").parse().unwrap()
}

/// Each run of a pair of amounts a band apart (one of `bands`) and `width` cells after them.
fn rows<'a>(lines: impl Iterator<Item = &'a str>, width: usize, bands: &[i64]) -> Vec<(i64, i64, Vec<String>)> {
    let re = cell_re();
    let mut out = vec![];
    for line in lines {
        let cells: Vec<String> = re.find_iter(line).filter_map(|m| m.ok()).map(|m| m.as_str().to_string()).collect();
        let mut i = 0;
        while i + 2 + width <= cells.len() {
            let (a, b) = (&cells[i], &cells[i + 1]);
            if !a.contains('*') && !b.contains('*') && bands.contains(&(number(b) - number(a))) {
                out.push((number(a), number(b), cells[i + 2..i + 2 + width].to_vec()));
                i += 2 + width;
            } else {
                i += 1;
            }
        }
    }
    out
}

/// The lines in order, checked to run without a gap or a double from `first` to `last`.
fn joined<T: Clone>(found: &BTreeMap<i64, (i64, T)>, first: i64, last: i64) -> Vec<(i64, i64, T)> {
    let (mut x, mut out) = (first, vec![]);
    while x < last {
        let Some((b, cells)) = found.get(&x) else { fail(format!("no line starts at {}", x)) };
        out.push((x, *b, cells.clone()));
        x = *b;
    }
    if out.len() != found.len() {
        fail(format!("{} lines off the run from {} to {}", found.len() - out.len(), first, last));
    }
    out
}

/// Section 3's lines: single is table c, married filing jointly (and a surviving spouse) a,
/// married filing separately d, the head of a household b.
fn tax(pdf: &str, year: i64) {
    let whole = text(pdf);
    let end = whole.find(&format!("{} Tax Computation Worksheet", year)).unwrap_or_else(|| fail("substring not found".into()));
    let lines = whole[..end].split('\n');
    let four = |s: &str| vec![s.to_string(); 4];
    // set out apart on its first page
    let mut found: BTreeMap<i64, (i64, Vec<String>)> = BTreeMap::from([(0, (5, four("0"))), (5, (15, four("1"))), (15, (25, four("2")))]);
    for (a, b, cells) in rows(lines, 4, &[5, 10, 25, 50]) {
        if a >= 25 {
            if found.get(&a).map(|f| *f != (b, cells.clone())).unwrap_or(false) {
                fail(format!("two readings of the line at {}", a));
            }
            found.insert(a, (b, cells));
        }
    }
    let table = joined(&found, 0, 100000);
    println!("Year,Table,Least,Under,Amount");
    for (i, tab) in "cadb".chars().enumerate() {
        for (a, b, cells) in &table {
            println!("{},{},{},{},{}", year, tab, a, b, number(&cells[i]));
        }
    }
}

#[derive(Clone, PartialEq)]
enum Cell {
    Amount(i64),
    Split(i64, i64), // the credit to the amount a note gives, and none from it
}

/// Section 32(f)'s lines: a column for each number of qualifying children, 0 to 3, on a return
/// other than a joint one (`other`) and on a joint one (`joint`).
fn eic(pdf: &str, year: i64) {
    let note = Regex::new(r"(?s)(\*+)\s+If the amount you are looking up from the worksheet is at least \$([\d,]+) but less than \$([\d,]+), and you have (no|one|two|three) qualifying child\w*.*?your credit is \$([\d,]+)\.").unwrap();
    let children_of = |w: &str| match w { "no" => 0, "one" => 1, "two" => 2, _ => 3 };
    let whole = text(pdf);
    let start = whole.find(&format!("{} Earned Income Credit (EIC) Table", year)).unwrap_or_else(|| fail("substring not found".into()));
    let mut found: BTreeMap<i64, (i64, Vec<Cell>)> = BTreeMap::new();
    for page in whole[start..].split('\u{c}') {
        let mut notes: BTreeMap<String, Vec<(i64, i64, i64, i64)>> = BTreeMap::new();
        let flat = bracton::text::split(page).join(" ");
        for c in note.captures_iter(&flat).filter_map(|c| c.ok()) {
            notes.entry(c[1].to_string()).or_default()
                .push((number(&c[2]), number(&c[3]), children_of(&c[4]), number(&c[5])));
        }
        for (a, b, cells) in rows(page.split('\n'), 8, &[49, 50]) {
            let mut line = vec![];
            for (i, cell) in cells.iter().enumerate() {
                let children = (i % 4) as i64;
                if cell.contains('*') {
                    let n: Vec<_> = notes.get(cell).into_iter().flatten().filter(|n| n.0 == a && n.2 == children).collect();
                    if n.len() != 1 {
                        fail(format!("no note for the mark {} at {}, {} children", cell, a, children));
                    }
                    line.push(Cell::Split(n[0].1, n[0].3));
                } else {
                    line.push(Cell::Amount(number(cell)));
                }
            }
            if found.get(&a).map(|f| *f != (b, line.clone())).unwrap_or(false) {
                fail(format!("two readings of the line at {}", a));
            }
            found.insert(a, (b, line));
        }
    }
    let last = found.values().map(|(b, _)| *b).max().unwrap_or_else(|| fail("no lines".into()));
    let table = joined(&found, 1, last);
    println!("Year,Return,Children,Least,Under,Amount");
    for (i, column) in ["other"; 4].iter().chain(["joint"; 4].iter()).enumerate() {
        for (a, b, cells) in &table {
            match cells[i] {
                Cell::Split(at, credit) => {
                    println!("{},{},{},{},{},{}", year, column, i % 4, a, at, credit);
                    println!("{},{},{},{},{},0", year, column, i % 4, at, b);
                }
                Cell::Amount(x) => println!("{},{},{},{},{},{}", year, column, i % 4, a, b, x),
            }
        }
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let year = argv.get(2).and_then(|y| y.parse().ok());
    match (argv.first().map(|s| s.as_str()), argv.get(1), year) {
        (Some("tax"), Some(pdf), Some(y)) => tax(pdf, y),
        (Some("eic"), Some(pdf), Some(y)) => eic(pdf, y),
        _ => fail("usage: i1040tt tax|eic i1040tt.pdf YEAR".into()),
    }
}
