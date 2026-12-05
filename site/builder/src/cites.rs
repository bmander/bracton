//! The declarations, rules and tables of some files, and what each cites, for the site's build.

use bracton::{fs, lang, text};
use std::path::Path;

const SHOWN: [&str; 9] = ["unit", "fact", "term", "stub", "judgment", "rule", "table", "contradiction", "exclusive"];

/// A cite written in a block: the place, the words, the line from the block's first, and where
/// the place is published.
#[derive(PartialEq)]
pub struct Cite {
    pub place: String,
    pub words: String,
    pub line: usize,
    pub url: String,
}

pub struct Block {
    pub line: usize,
    pub code: String,
    pub cites: Vec<Cite>,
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
    let mut blocks: Vec<Block> = vec![];
    let mut open = false; // whether an indented line goes on the last block
    for (n, line) in text::splitlines(&text).iter().enumerate() {
        let indented = line.chars().next().map(text::is_space).unwrap_or(false);
        let word = text::split(line).first().copied();
        if indented && !text::strip(line).is_empty() && open {
            let b = blocks.last_mut().unwrap();
            b.code.push('\n');
            b.code.push_str(line);
        } else if word.map(|w| SHOWN.contains(&w)).unwrap_or(false) && !indented {
            open = true;
            blocks.push(Block { line: n + 1, code: line.to_string(), cites: vec![] });
        } else {
            open = false; // a blank line, a comment or another kind of block ends it
        }
    }
    let all = program.rules.iter().flat_map(|r| &r.cites).chain(program.contradictions.iter().flat_map(|c| &c.cites));
    for c in all {
        if c.where_.path.as_deref() != main.path.as_ref() {
            continue;
        }
        // the last block to start before the cite: blocks start on lines in order
        let i = blocks.partition_point(|b| b.line <= c.where_.line);
        let Some(block) = i.checked_sub(1).map(|i| &mut blocks[i]) else { continue };
        let cite = Cite { place: c.place.clone(), words: c.words.clone(), line: c.where_.line - block.line,
                          url: c.url(&program) };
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
        blocks,
        stubs,
    })
}
