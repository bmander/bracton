//! The text of each section the rules cite, kept in documents/CODE/EDITION/SECTION.json beside the
//! document, so that a cite can be checked without the publisher: by `bracton check`, and in an
//! editor. Each is the section as the site reads it: its title, the page it starts on in the
//! edition's PDF, and its paragraphs, each with the subdivision it is in, as `(a)(2)(B)`.

use crate::{fail, read, Site};
use bracton::lang::{self, Cited};
use bracton::threads::parallel;
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Each document and edition the rules cite, the sections of it they cite or are labelled with, and
/// the public laws the rules cite as set out in the notes under each: of its notes, those that name
/// one are kept.
pub type Sections = BTreeMap<(String, String), BTreeMap<String, BTreeSet<String>>>;

fn brac_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    entries.sort();
    for e in entries {
        if e.is_dir() {
            brac_files(&e, out);
        } else if e.extension().map(|x| x == "brac").unwrap_or(false) {
            out.push(e);
        }
    }
}

/// The sections every file under rules/ cites, or is about by a label, or defines a fact by.
pub fn cited(root: &Path) -> Sections {
    let mut paths = vec![];
    brac_files(&root.join("rules"), &mut paths);
    let each = parallel(&paths, |path| {
        let program = lang::load(path, None).unwrap_or_else(|e| fail(e.to_string()));
        let main = program.sources.len() - 1;
        let mut out: Vec<(String, String, String, Option<String>)> = vec![];
        let mut keep = |place: Option<bracton::cite::Place>| {
            let Some(p) = place else { return };
            // a law set out in the notes is in those of the section the file is about
            let (p, law) = if !p.work.noted {
                (p, None)
            } else {
                let law = p.code.trim_start_matches(&p.work.code).to_string();
                match p.host {
                    Some(host) => (*host, Some(law)),
                    None => return,
                }
            };
            // a section, not a chapter a file is about
            if let (Some(e), Some(a)) = (p.edition, &p.address) {
                if p.work.system.read(&a.section).is_some() {
                    out.push((p.code.clone(), e.name.clone(), a.section.clone(), law));
                }
            }
        };
        let all: Vec<&dyn Cited> = program.rules.iter().map(|r| r as &dyn Cited)
            .chain(program.contradictions.iter().map(|c| c as &dyn Cited)).filter(|r| r.ruleset() == main).collect();
        for r in all {
            let own = r.label().split_once('/').map(|x| x.1).unwrap_or("");
            keep(program.label_place(main, own));
        }
        for c in program.all_cites().filter(|c| c.ruleset == main) {
            keep(program.cite_place(c));
        }
        out
    });
    let mut cited = Sections::new();
    for (code, edition, section, law) in each.into_iter().flatten() {
        let laws = cited.entry((code, edition)).or_default().entry(section).or_default();
        laws.extend(law);
    }
    cited
}

/// A section as the index keeps it: a paragraph to a line, so that a change to one is a line; and,
/// where they are wanted, the notes under it, one to a line.
fn render(number: &str, section: &Json, laws: &BTreeSet<String>) -> String {
    let s = |v: &Json| serde_json::to_string(v).unwrap();
    let mut out = format!("{{\"section\": {}, \"title\": {}, \"page\": {},\n \"paras\": [",
        s(&Json::from(number)), s(&section["title"]), s(&section["page"]));
    let paras = section["paras"].as_array().unwrap();
    for (i, p) in paras.iter().enumerate() {
        out.push_str(&format!("\n  {{\"c\": {}, \"i\": {}, \"h\": {}, \"t\": {}}}{}", s(&p["c"]), s(&p["i"]), s(&p["h"]),
            s(&p["t"]), if i + 1 < paras.len() { "," } else { "" }));
    }
    out.push_str("\n ]");
    if !laws.is_empty() {
        out.push_str(",\n \"notes\": [");
        let names = |n: &&Json| n["pl"].as_array().map(|pl| pl.iter().any(|l| laws.contains(l.as_str().unwrap_or("")))).unwrap_or(false);
        let all: Vec<&Json> = section["notes"].as_array().map(|n| n.iter().filter(names).collect()).unwrap_or_default();
        for (i, n) in all.iter().enumerate() {
            out.push_str(&format!("\n  {{\"h\": {}, \"pl\": {}, \"t\": {}}}{}", s(&n["h"]), s(&n["pl"]), s(&n["t"]),
                if i + 1 < all.len() { "," } else { "" }));
        }
        out.push_str("\n ]");
    }
    out.push_str("}\n");
    out
}

/// Each section of the Code cited that the chapters read do not hold, from its own page: the one
/// the edition's `notes` link opens, govinfo's page for the section.
pub fn fetch_rest(site: &Site, text: &mut BTreeMap<String, Json>, cited: &Sections) {
    let Some((code, edition)) = site.document.split_once('@') else { return };
    let Some(wanted) = cited.get(&(code.to_string(), edition.to_string())) else { return };
    let registry = bracton::cite::Registry::read(&site.root).unwrap_or_else(|e| fail(e.0));
    let Some(work) = registry.work(code) else { return };
    let Some(link) = work.edition(edition).map(|e| e.notes.clone()).filter(|n| !n.is_empty()) else { return };
    let missing: Vec<&String> = wanted.keys().filter(|s| !text.contains_key(*s)).collect();
    let pages: Vec<(String, PathBuf)> = missing.iter().map(|number| {
        let address = bracton::cite::Address { section: number.to_string(), path: vec![] };
        let url = bracton::cite::fill(&link, work.system, Some(&address));
        (number.to_string(), site.fetched(&format!("{}-{}-sec{}.htm", code, edition, number), &url))
    }).collect();
    for (number, page) in pages {
        if let Some(section) = crate::usc::sections(&read(&page)).remove(&number) {
            text.insert(number, section);
        }
    }
}

/// Write the sections of the site's document that the rules cite, and take away those they no
/// longer do; or, with `check`, only say which are not as written. How many are not.
pub fn write(site: &Site, text: &BTreeMap<String, Json>, cited: &Sections, check: bool) -> usize {
    let (code, edition) = site.document.split_once('@').unwrap_or_else(|| fail(format!("{}: the document is written \
        CODE@EDITION, not {}", site.id, site.document)));
    let dir = site.root.join(bracton::cite::DIRECTORY).join(code).join(edition);
    let empty = BTreeMap::new();
    let wanted = cited.get(&(code.to_string(), edition.to_string())).unwrap_or(&empty);
    let missing: Vec<&String> = wanted.keys().filter(|s| !text.contains_key(*s)).collect();
    let mut stale = 0;
    if !check {
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| fail(format!("{}: {}", dir.display(), e)));
    }
    for (number, laws) in wanted.iter().filter(|(s, _)| text.contains_key(*s)) {
        let path = dir.join(format!("{}.json", number));
        let rendered = render(number, &text[number], laws);
        if path.exists() && read(&path) == rendered {
            continue;
        }
        stale += 1;
        if check {
            eprintln!("{}: not as the text has it", path.display());
        } else {
            std::fs::write(&path, rendered).unwrap_or_else(|e| fail(format!("{}: {}", path.display(), e)));
        }
    }
    let kept: Vec<PathBuf> = std::fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    for path in kept {
        let number = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if wanted.contains_key(&number) && text.contains_key(&number) {
            continue;
        }
        stale += 1;
        if check {
            eprintln!("{}: no longer cited", path.display());
        } else {
            std::fs::remove_file(&path).unwrap_or_else(|e| fail(format!("{}: {}", path.display(), e)));
        }
    }
    println!("{}: {} sections cited, {} of them read{}", site.document, wanted.len(),
        wanted.len() - missing.len(), if missing.is_empty() { String::new() } else {
            format!("; not: {}", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) });
    stale
}
