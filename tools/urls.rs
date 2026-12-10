//! Print where each rule of some files, and each place they cite, is published: a line for each,
//! in the order written, the address without the words it opens at.
//!
//!     cargo run --release -p tools --bin urls -- rules > before.tsv
//!
//! A directory means every .brac file under it. Two runs, before and after a change to how
//! places are written, show by their difference what the change moved.

use bracton::lang::{self, Cited};
use std::path::{Path, PathBuf};

fn files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(path).unwrap().flatten().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            files(&e, out);
        }
    } else if path.extension().map(|e| e == "brac").unwrap_or(false) {
        out.push(path.to_path_buf());
    }
}

/// The address without the words it opens at.
fn bare(url: &str) -> &str {
    match url.find(":~:text=") {
        Some(i) => url[..i].trim_end_matches('#'),
        None => url,
    }
}

fn main() {
    let mut paths = vec![];
    for arg in std::env::args().skip(1) {
        files(Path::new(&arg), &mut paths);
    }
    for path in paths {
        let program = match lang::load(&path, None) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        };
        let main = program.sources.len() - 1;
        let shown = path.display();
        let mut lines: Vec<(usize, String)> = vec![];
        let cited: Vec<&dyn Cited> = program.rules.iter().map(|r| r as &dyn Cited)
            .chain(program.contradictions.iter().map(|c| c as &dyn Cited)).filter(|c| c.ruleset() == main).collect();
        let line_of = |r: &dyn Cited| {
            program.rules.iter().find(|x| *x.label == *r.label()).map(|x| x.where_.line)
                .or_else(|| program.contradictions.iter().find(|x| *x.label == *r.label()).map(|x| x.where_.line))
                .unwrap_or(0)
        };
        for r in cited {
            let own = r.label().split_once('/').map(|x| x.1).unwrap_or("");
            lines.push((line_of(r), format!("{}:{}\t{}\t{}", shown, line_of(r), own, r.url(&program))));
            for c in r.cites() {
                let place = if c.document.is_empty() { c.place.clone() } else { format!("{} {}", c.document, c.place) };
                lines.push((c.where_.line, format!("{}:{}\tcites {}\t{}", shown, c.where_.line, place,
                    bare(&c.url(&program)))));
            }
        }
        lines.sort();
        lines.dedup();
        for (_, line) in lines {
            println!("{}", line);
        }
    }
}
