//! Derive the two small Unicode tables the language uses to warn about names that deceive.
//!
//!     cargo run --release -p tools --bin unicode_data -- Scripts.txt confusables.txt
//!
//! Scripts.txt is from https://www.unicode.org/Public/<version>/ucd/ and confusables.txt from
//! https://www.unicode.org/Public/security/<version>/. The output goes to src/unicode/: runs of
//! code points with their script, and each confusable character with its prototype (UTS #39).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const NOTICE: &str = "# Derived from Unicode data files. Copyright Unicode, Inc. Used under the Unicode License\n\
                      # v3: https://www.unicode.org/license.txt\n";

fn out_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("src").join("unicode")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{}: {}", path.display(), e);
        std::process::exit(1)
    })
}

fn uncommented(line: &str) -> &str {
    bracton::text::strip(line.split('#').next().unwrap_or(""))
}

fn scripts(path: &Path) -> usize {
    let text = read(path);
    let version = text.lines().next().unwrap_or("").trim_start_matches(['#', ' ']).to_string();
    let mut runs: Vec<(u32, u32, String)> = vec![];
    for line in bracton::text::splitlines(&text) {
        let line = uncommented(line);
        if line.is_empty() {
            continue;
        }
        let (cps, script) = line.split_once(';').unwrap();
        let (cps, script) = (cps.trim(), script.trim());
        let (lo, hi) = cps.split_once("..").unwrap_or((cps, cps));
        runs.push((u32::from_str_radix(lo, 16).unwrap(), u32::from_str_radix(hi, 16).unwrap(), script.to_string()));
    }
    runs.sort();
    let mut merged: Vec<(u32, u32, String)> = vec![];
    for (lo, hi, s) in runs {
        match merged.last_mut() {
            Some(last) if last.2 == s && last.1 + 1 == lo => last.1 = hi,
            _ => merged.push((lo, hi, s)),
        }
    }
    let mut out = format!("{}# From {}. First, last, script.\n", NOTICE, version);
    for (lo, hi, s) in &merged {
        writeln!(out, "{:X} {:X} {}", lo, hi, s).unwrap();
    }
    std::fs::write(out_dir().join("scripts.txt"), out).unwrap();
    merged.len()
}

fn confusables(path: &Path) -> usize {
    let text = read(path);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let date = regex::Regex::new(r"# Date: (.*)").unwrap().captures(text)
        .map(|c| c[1].to_string()).unwrap_or_else(|| "an unknown date".into());
    let mut out = format!("{}# From confusables.txt of {}. Character, then its prototype.\n", NOTICE, date);
    let mut n = 0;
    for line in bracton::text::splitlines(text) {
        let line = uncommented(line);
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split(';').map(|x| x.trim()).collect();
        writeln!(out, "{} {}", parts[0], parts[1].replace(' ', ".")).unwrap();
        n += 1;
    }
    std::fs::write(out_dir().join("confusables.txt"), out).unwrap();
    n
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.len() != 2 {
        eprintln!("usage: unicode_data Scripts.txt confusables.txt");
        std::process::exit(2);
    }
    std::fs::create_dir_all(out_dir()).unwrap();
    println!("{} runs of scripts", scripts(Path::new(&argv[0])));
    println!("{} confusables", confusables(Path::new(&argv[1])));
}
