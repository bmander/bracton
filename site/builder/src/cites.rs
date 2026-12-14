//! The declarations, rules and tables of some files, and what each cites, for the site's build.

use bracton::{fs, lang, text};
use std::path::Path;

const SHOWN: [&str; 10] = ["unit", "types", "fact", "term", "stub", "judgment", "rule", "table", "contradiction", "exclusive"];

/// A cite written in a block: the place, the words, the line from the block's first, and where
/// the place is published. One outside the text the site prints is a link to where it is published.
#[derive(PartialEq)]
pub struct Cite {
    pub place: String,
    pub words: String,
    pub line: usize,
    pub url: String,
    pub outside: bool,
}

pub struct Block {
    pub line: usize,
    pub code: String,
    pub cites: Vec<Cite>,
    /// what is left to do in it: a stub, a rule or table whose law is `unencoded`, or a fact that
    /// stands in for law not encoded, with where that law is
    pub todo: Option<Todo>,
}

pub struct Todo {
    pub kind: &'static str,
    pub place: String,
}

pub struct File {
    pub path: String,
    pub about: String,
    /// the section whose notes set out the public laws it cites
    pub noted: Option<String>,
    pub blocks: Vec<Block>,
    pub stubs: Vec<String>,
}

/// Whether a place is in the edition of the document the file is about, the text the site prints.
fn printed(program: &lang::Program, place: &bracton::cite::Place) -> bool {
    let main = program.sources.len() - 1;
    let Some(own) = program.sources[main].documents.first() else { return false };
    let Some(work) = program.registry(main).and_then(|r| r.work(&own.code)) else { return false };
    place.code == own.code && place.edition.map(|e| &e.name) == work.edition(&own.edition).map(|e| &e.name)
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
            blocks.push(Block { line: n + 1, code: line.to_string(), cites: vec![], todo: None });
        } else {
            open = false; // a blank line, a comment or another kind of block ends it
        }
    }
    let decls = program.terms.values().chain(program.facts.values()).chain(program.judgments.values());
    let decl_types = program.terms.values().chain(program.facts.values()).chain(program.judgments.values())
        .flat_map(|d| d.types.iter().filter_map(|t| t.as_ref()).chain(d.value_type.iter()));
    let type_cites = program.sources.iter().flat_map(|s| s.types.values()).chain(decl_types)
        .flat_map(|t| t.cites.iter().flatten());
    let all = program.rules.iter().flat_map(|r| &r.cites).chain(program.contradictions.iter().flat_map(|c| &c.cites))
        .chain(decls.flat_map(|d| &d.cites)).chain(type_cites);
    for c in all {
        if c.where_.path.as_deref() != main.path.as_ref() {
            continue;
        }
        // the last block to start before the cite: blocks start on lines in order
        let i = blocks.partition_point(|b| b.line <= c.where_.line);
        let Some(block) = i.checked_sub(1).map(|i| &mut blocks[i]) else { continue };
        // A cite of a law the notes set out is looked for there, as PL114-113.205(c). One of
        // another document, or another edition, is not in the text the site prints.
        let (place, outside) = if c.document.is_empty() {
            (c.place.clone(), false)
        } else {
            match program.cite_place(c) {
                Some(p) if p.work.noted && c.place.is_empty() => (p.code.clone(), false),
                Some(p) if p.work.noted => (format!("{}.{}", p.code, c.place), false),
                Some(p) if printed(&program, &p) => (c.place.clone(), false),
                Some(p) => (p.written(), true),
                None => continue,
            }
        };
        let cite = Cite { place, words: c.words.clone(), line: c.where_.line - block.line, url: c.url(&program), outside };
        if !block.cites.contains(&cite) {
            block.cites.push(cite);
        }
    }
    // what is left to do: each found where it is declared or written, in the block it starts in
    let ours = |w: &bracton::where_::Where| w.path.as_deref() == main.path.as_ref();
    let mut todo: Vec<(usize, Todo)> = vec![];
    for d in program.terms.values().filter(|d| d.stub && ours(&d.where_)) {
        todo.push((d.where_.line, Todo { kind: "stub", place: String::new() }));
    }
    for d in program.facts.values().filter(|d| !d.defined_in.is_empty() && ours(&d.where_)) {
        todo.push((d.where_.line, Todo { kind: "defined", place: d.defined_in.clone() }));
    }
    for r in program.rules.iter().filter(|r| ours(&r.where_)) {
        if r.head.as_ref().map(|h| matches!(h.value, lang::Expr::Unencoded)).unwrap_or(false) {
            todo.push((r.where_.line, Todo { kind: "unencoded", place: String::new() }));
        }
    }
    for (line, t) in todo {
        let i = blocks.partition_point(|b| b.line <= line);
        if let Some(block) = i.checked_sub(1).map(|i| &mut blocks[i]) {
            block.todo.get_or_insert(t);
        }
    }
    for b in blocks.iter_mut().filter(|b| b.todo.is_none()) {
        // a table whose rows are not all its law: `otherwise unencoded`
        let first = b.code.lines().next().unwrap_or("");
        if text::split(first).first() == Some(&"table") && lang::strip_comment(first).contains("otherwise unencoded") {
            b.todo = Some(Todo { kind: "unencoded", place: String::new() });
        }
    }
    let resolved = fs::resolve(path);
    let relative = resolved.strip_prefix(root).map_err(|_| format!("{} is not under {}", resolved.display(), root.display()))?;
    let mut stubs: Vec<String> = program.terms.iter().filter(|(_, d)| d.stub).map(|(p, _)| p.to_string()).collect();
    stubs.sort();
    let index = program.sources.len() - 1;
    let noted = program.noted_under(index).and_then(|p| p.address).map(|a| a.section);
    Ok(File {
        path: relative.to_string_lossy().to_string(),
        about: main.title.split(':').next().unwrap_or("").to_string(),
        noted,
        blocks,
        stubs,
    })
}
