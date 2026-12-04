//! The declarations, rules and tables of some files, and what each cites, for the site's build.

use bracton::lang::{self, Cite};
use bracton::{fs, text};
use serde_json::{json, Map, Value as Json};
use std::collections::BTreeMap;
use std::path::Path;

const SHOWN: [&str; 9] = ["unit", "fact", "term", "stub", "judgment", "rule", "table", "contradiction", "exclusive"];

pub struct Block {
    pub line: usize,
    pub code: String,
    pub cites: Vec<Json>,
}

pub struct File {
    pub path: String,
    pub about: String,
    pub blocks: Vec<Block>,
    pub stubs: Vec<String>,
}

/// The file's blocks, each with its text and where each cite is written in it.
pub fn cited(root: &Path, path: &Path) -> Result<File, String> {
    let program = lang::load(path, None).map_err(|e| e.to_string())?;
    let main = program.main();
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let lines = text::splitlines(&text);
    let mut blocks: BTreeMap<usize, Block> = BTreeMap::new();
    let mut first: Option<usize> = None;
    for (n, line) in lines.iter().enumerate() {
        let indented = line.chars().next().map(text::is_space).unwrap_or(false);
        let word = text::split(line).first().copied();
        if indented && !text::strip(line).is_empty() && first.is_some() {
            let b = blocks.get_mut(&first.unwrap()).unwrap();
            b.code.push('\n');
            b.code.push_str(line);
        } else if word.map(|w| SHOWN.contains(&w)).unwrap_or(false) && !indented {
            first = Some(n);
            blocks.insert(n, Block { line: n + 1, code: line.to_string(), cites: vec![] });
        } else {
            first = None; // a blank line, a comment or another kind of block ends it
        }
    }
    let starts: Vec<usize> = blocks.keys().copied().collect();
    let all: Vec<&Cite> = program.rules.iter().flat_map(|r| &r.cites)
        .chain(program.contradictions.iter().flat_map(|c| &c.cites)).collect();
    for c in all {
        if c.where_.path.as_deref() != main.path.as_ref() {
            continue;
        }
        let Some(&first) = starts.iter().filter(|&&s| s < c.where_.line).max() else { continue };
        let block = blocks.get_mut(&first).unwrap();
        let mut cite = Map::new();
        cite.insert("place".into(), json!(c.place));
        cite.insert("words".into(), json!(c.words));
        cite.insert("line".into(), json!(c.where_.line - 1 - first));
        cite.insert("url".into(), json!(c.url(&program)));
        let cite = Json::Object(cite);
        if !block.cites.contains(&cite) {
            block.cites.push(cite);
        }
    }
    let resolved = fs::resolve(path);
    let relative = resolved.strip_prefix(root).map_err(|_| format!("{} is not under {}", resolved.display(), root.display()))?;
    let mut stubs: Vec<String> = program.terms.iter().filter(|(_, d)| d.stub).map(|(p, _)| p.to_string()).collect();
    stubs.sort();
    Ok(File {
        path: relative.to_string_lossy().to_string(),
        about: main.title.split(':').next().unwrap_or("").to_string(),
        blocks: blocks.into_values().collect(),
        stubs,
    })
}
