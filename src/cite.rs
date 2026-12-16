//! Documents, the ways their provisions are addressed, and the place in one a label or a cite
//! names.
//!
//! A document is written down once, in documents/CODE.toml under a project's root:
//!
//! ```text
//! name = "Revised Code of Washington"
//! system = "rcw"                        # how its provisions are addressed: 84.36.381(5)(b)(ii)
//! default = "2026"                      # the edition a file means that names none
//!
//! [editions.2026]
//! title = "Revised Code of Washington, 2026 edition"
//! link = "https://app.leg.wa.gov/RCW/default.aspx?cite={section}"
//! ```
//!
//! A file says which documents its labels are places in, the first being its own:
//!
//! ```text
//! document RCW@2026 84.36.381           # the document, an edition, and the place a label in no
//! document WAC                          #   document's form, such as `amounts`, is about
//! ```
//!
//! and a cite may name any document: `cites USC26 62(a) "words"`, `cites RCW@2023 84.36.381(5)`.
//! What a place is published at, and what it says, are the document's business, not the file's.

use crate::project::ProjectError;
use crate::{fs, text};
use indexmap::IndexMap;
use regex::Regex;
use std::path::Path;
use std::sync::OnceLock;

pub const DIRECTORY: &str = "documents";

/// How a document's provisions are addressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// a section of the United States Code: 45AA(b)(1)(A)
    Usc,
    /// a section of the Revised Code of Washington, title.chapter.section: 84.36.381(5)(b)(ii)
    Rcw,
    /// a section of the Washington Administrative Code, title-chapter-section: 296-128-535(1)(c)
    Wac,
    /// a section of the Code of Federal Regulations, part.section: 778.113(b), 541.600(a)
    Cfr,
    /// a Treasury regulation, part.section-number: 31.3402(f)(3)-1(a), 301.7701-4(c)(1)
    Treasreg,
    /// title.chapter.section, its subsections after dots: 5.38.040.A.4
    Dotted,
    /// chapter-section: 70-050(1)(a), 5-013(4)(b)
    Numbered,
    /// no addresses: the document as a whole
    Plain,
}

pub const SYSTEMS: [(&str, System); 8] = [("usc", System::Usc), ("rcw", System::Rcw), ("wac", System::Wac),
    ("cfr", System::Cfr), ("treasreg", System::Treasreg), ("dotted", System::Dotted), ("numbered", System::Numbered),
    ("plain", System::Plain)];

/// A provision: its section, and the subdivisions below it, outermost first.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Address {
    pub section: String,
    pub path: Vec<String>,
}

/// The citation a gloss ends with, in parentheses, as "net short-term capital loss (section
/// 1222(6))": where the law says it, which a `cites` line says as a link. Only places, none of the
/// gloss's own words, as "(RCW 82.04.4284)" or "(section 105(a) and (e))".
pub fn gloss_cites(gloss: &str) -> Option<&str> {
    static R: OnceLock<Regex> = OnceLock::new();
    const NAMED: &str = r"(?:RCW|sections?|subsections?|paragraphs?|IRC sec\.|26 U\.S\.C\. Sec\.|Pub\. L\.|Treas\. Reg\.|WAC|SMC|K\.C\.C\.|KCC)";
    const PLACE: &str = r"[0-9A-Za-z.()\-–]+";
    let pattern = format!(r"\(({n} {p}(?:(?:, |; | and | or | through ){p})*(?:(?:, |; ){n} {p}(?:(?:, |; | and | or | through ){p})*)*)\)\.?$",
                          n = NAMED, p = PLACE);
    let r = regex(&R, &pattern);
    r.captures(gloss.trim_end()).map(|m| m.get(1).unwrap().as_str())
}

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

/// Subdivisions in parentheses, (a)(2)(B), and what follows them.
fn parenthesized(text: &str) -> (Vec<String>, &str) {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = regex(&R, r"^\(([^()\s]+)\)");
    let mut path = vec![];
    let mut rest = text;
    while let Some(m) = r.captures(rest) {
        path.push(m[1].to_string());
        rest = &rest[m[0].len()..];
    }
    (path, rest)
}

/// Whether what follows an address leaves it whole: nothing, or a `-` before more of a label.
fn ends(rest: &str) -> bool {
    rest.is_empty() || rest.starts_with('-')
}

impl System {
    pub fn named(name: &str) -> Option<System> {
        SYSTEMS.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
    }

    pub fn name(self) -> &'static str {
        SYSTEMS.iter().find(|(_, s)| *s == self).map(|(n, _)| *n).unwrap()
    }

    /// The section at the start of a word, in full or, with `part`, as a part of the document
    /// (a chapter) as well.
    fn section(self, word: &str, part: bool) -> Option<usize> {
        static FULL: [OnceLock<Regex>; 7] = [const { OnceLock::new() }; 7];
        static PART: [OnceLock<Regex>; 7] = [const { OnceLock::new() }; 7];
        let (i, full, partial) = match self {
            System::Usc => (0, r"^\d+[A-Z]*", r"^\d+[A-Z]*"),
            System::Rcw => (1, r"^\d+[A-Z]?\.\d+[A-Z]?\.\d+[A-Z]?", r"^\d+[A-Z]?\.\d+[A-Z]?"),
            System::Wac => (2, r"^\d+-\d+[A-Z]?-\d+[A-Z]?", r"^\d+-\d+[A-Z]?"),
            System::Cfr => (3, r"^\d+\.\d+[a-z]?", r"^\d+"),
            System::Treasreg => (4, r"^\d+\.\d+[A-Za-z]?(?:\([^()\s]+\))*-\d+[A-Z]?", r"^\d+\.\d+[A-Za-z]?"),
            System::Dotted => (5, r"^\d+[A-Z]?\.\d+[A-Z]?\.\d+[A-Z]?", r"^\d+[A-Z]?\.\d+[A-Z]?"),
            System::Numbered => (6, r"^\d+-\d+", r"^\d+"),
            System::Plain => return None,
        };
        if let Some(m) = regex(&FULL[i], full).find(word) {
            return Some(m.end());
        }
        if part {
            return regex(&PART[i], partial).find(word).map(|m| m.end());
        }
        None
    }

    /// Subdivisions written after a section, and what follows them.
    fn subdivisions(self, text: &str) -> (Vec<String>, &str) {
        if self != System::Dotted {
            return parenthesized(text);
        }
        static R: OnceLock<Regex> = OnceLock::new();
        let m = regex(&R, r"^(?:\.[A-Za-z0-9]+)*").find(text).unwrap();
        let path = text[..m.end()].split('.').filter(|p| !p.is_empty()).map(str::to_string).collect();
        (path, &text[m.end()..])
    }

    /// The address a word starts with, and what follows it: nothing, or `-` and more of a label.
    /// `152(b)(3)(A)-cut` is 152(b)(3)(A), then `-cut`.
    pub fn read(self, word: &str) -> Option<(Address, &str)> {
        self.read_as(word, false)
    }

    /// An address as a file's `document` line gives it, which may be a part of the document, such
    /// as a chapter: 82.04, 14.19.
    pub fn read_part(self, word: &str) -> Option<Address> {
        self.read_as(word, true).filter(|(_, rest)| rest.is_empty()).map(|(a, _)| a)
    }

    fn read_as(self, word: &str, part: bool) -> Option<(Address, &str)> {
        let end = self.section(word, part)?;
        let (path, rest) = self.subdivisions(&word[end..]);
        if !ends(rest) {
            return None;
        }
        Some((Address { section: word[..end].to_string(), path }, rest))
    }

    /// The address as it is written: 45P(b)(3), 5.38.040.A.4.
    pub fn write(self, address: &Address) -> String {
        format!("{}{}", address.section, self.write_path(&address.path))
    }

    fn write_path(self, path: &[String]) -> String {
        if self == System::Dotted {
            path.iter().map(|p| format!(".{}", p)).collect()
        } else {
            path.iter().map(|p| format!("({})", p)).collect()
        }
    }
}

/// Subdivisions alone, a place in the section a file is about: `(b)(2)(i)` or `(2)(d)-wage`.
pub fn relative(word: &str) -> Option<(Vec<String>, &str)> {
    let (path, rest) = parenthesized(word);
    if path.is_empty() || !ends(rest) {
        return None;
    }
    Some((path, rest))
}

/// One edition of a document: where its provisions are published.
#[derive(Clone, Debug, PartialEq)]
pub struct Edition {
    pub name: String,
    pub title: String,
    /// the address of a provision: {section}, {path}, {path|_}, and {1}, {2}… for the parts of
    /// the section between its dots and dashes
    pub link: String,
    /// the address of the notes set out under a section, for the laws they quote
    pub notes: String,
    /// addresses for the provisions under some sections or parts, before `link`: the longest wins
    pub links: Vec<(String, String)>,
}

/// A document, or a family of them (each public law), and its editions.
#[derive(Clone, Debug, PartialEq)]
pub struct Work {
    pub code: String,
    pub name: String,
    pub system: System,
    pub default: String,
    pub editions: IndexMap<String, Edition>,
    /// for a family, what follows the code in each member's: `\d+-\d+` makes PL114-113 one
    pub family: Option<Pattern>,
    /// published as set out in the notes of the section the citing file is about
    pub noted: bool,
}

/// A pattern, the same as another written the same.
#[derive(Clone, Debug)]
pub struct Pattern(pub Regex);

impl PartialEq for Pattern {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}

impl Work {
    pub fn edition(&self, name: &str) -> Option<&Edition> {
        self.editions.get(if name.is_empty() { self.default.as_str() } else { name })
    }

    /// The length of this document's code, or a member's, at the start of a word, where it is
    /// followed by nothing, `.` or `-`.
    fn starts(&self, word: &str) -> Option<usize> {
        let tail = word.strip_prefix(&self.code)?;
        let len = match &self.family {
            None => self.code.len(),
            Some(f) => self.code.len() + f.0.find(tail)?.end(),
        };
        let after = &word[len..];
        (after.is_empty() || after.starts_with('.') || after.starts_with('-')).then_some(len)
    }
}

/// The documents of a project, by code.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Registry {
    pub works: IndexMap<String, Work>,
}

impl Registry {
    /// The document a code names, or the family it is one of.
    pub fn work(&self, code: &str) -> Option<&Work> {
        if let Some(w) = self.works.get(code) {
            return w.family.is_none().then_some(w);
        }
        self.works.values().find(|w| w.family.is_some() && w.starts(code) == Some(code.len()))
    }

    /// A document's code at the start of a label, as in PL108-27.301(c): the code, and the rest
    /// after its `.`, or from its `-`.
    pub fn prefixed<'a>(&self, word: &'a str) -> Option<(&'a str, &'a str)> {
        let len = self.works.values().filter_map(|w| w.starts(word)).max()?;
        let rest = &word[len..];
        Some((&word[..len], rest.strip_prefix('.').unwrap_or(rest)))
    }

    /// documents/*.toml under the project's root. None there is none.
    pub fn read(root: &Path) -> Result<Registry, ProjectError> {
        let dir = root.join(DIRECTORY);
        let mut works = IndexMap::new();
        for path in fs::files_in(&dir) {
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let code = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
            let work = read_work(&path, &code)?;
            works.insert(code, work);
        }
        Ok(Registry { works })
    }
}

const WORK_FIELDS: [&str; 6] = ["name", "system", "default", "family", "noted", "editions"];
const EDITION_FIELDS: [&str; 5] = ["title", "link", "notes", "links", "source"];

fn unknown(shown: &str, table: &toml::Table, known: &[&str]) -> Result<(), ProjectError> {
    let mut extra: Vec<&str> = table.keys().map(|k| k.as_str()).filter(|k| !known.contains(k)).collect();
    extra.sort();
    if extra.is_empty() {
        return Ok(());
    }
    Err(ProjectError(format!("{}: {} {} not known here. The fields are {}.", shown, extra.join(", "),
        if extra.len() == 1 { "is" } else { "are" }, known.join(", "))))
}

fn words(shown: &str, table: &toml::Table, field: &str, required: bool) -> Result<String, ProjectError> {
    match table.get(field) {
        Some(toml::Value::String(s)) if !text::strip(s).is_empty() => Ok(s.clone()),
        None if !required => Ok(String::new()),
        _ => Err(ProjectError(format!("{}: {} is required, as text in quotes: {} = \"...\"", shown, field, field))),
    }
}

/// A link as an edition gives it: an http address, with only the places it knows to fill.
fn template(shown: &str, link: &str) -> Result<(), ProjectError> {
    if !(link.starts_with("http://") || link.starts_with("https://")) {
        return Err(ProjectError(format!("{}: a link is to an http or https address; not {}", shown, text::repr(link))));
    }
    static R: OnceLock<Regex> = OnceLock::new();
    for m in regex(&R, r"\{([^{}]*)\}").captures_iter(link) {
        let known = ["section", "path", "path|_"].contains(&&m[1]) || matches!(m[1].parse::<usize>(), Ok(1..=9));
        if !known {
            return Err(ProjectError(format!("{}: a link fills {{section}}, {{path}}, {{path|_}} and {{1}} to {{9}}; \
                not {}", shown, &m[0])));
        }
    }
    Ok(())
}

fn read_work(path: &Path, code: &str) -> Result<Work, ProjectError> {
    let shown = path.display().to_string();
    if !regex(&CODE, r"^[A-Za-z][A-Za-z0-9_]*$").is_match(code) {
        return Err(ProjectError(format!("{}: a document's code is letters, digits and _, starting with a \
            letter, as in USC26; not {}", shown, text::repr(code))));
    }
    let text = fs::read_to_string(path).map_err(|e| ProjectError(e.to_string()))?;
    let data: toml::Table = toml::from_str(&text).map_err(|e| {
        let message = e.message().to_string();
        ProjectError(format!("{}: {}", shown, message.lines().next().unwrap_or("").trim()))
    })?;
    unknown(&shown, &data, &WORK_FIELDS)?;
    let name = words(&shown, &data, "name", true)?;
    let system_name = words(&shown, &data, "system", true)?;
    let Some(system) = System::named(&system_name) else {
        let names: Vec<&str> = SYSTEMS.iter().map(|(n, _)| *n).collect();
        return Err(ProjectError(format!("{}: system is one of {}; not {}", shown, names.join(", "),
            text::repr(&system_name))));
    };
    let family = match words(&shown, &data, "family", false)? {
        f if f.is_empty() => None,
        f => Some(Pattern(Regex::new(&format!("^(?:{})", f)).map_err(|_| {
            ProjectError(format!("{}: family is a pattern, such as '\\d+-\\d+'; not {}", shown, text::repr(&f)))
        })?)),
    };
    let noted = match data.get("noted") {
        None => false,
        Some(toml::Value::Boolean(b)) => *b,
        Some(_) => return Err(ProjectError(format!("{}: noted is true or false", shown))),
    };
    let mut editions = IndexMap::new();
    match data.get("editions") {
        None => {}
        Some(toml::Value::Table(t)) => {
            for (edition, value) in t {
                let at = format!("{}: editions.{}", shown, edition);
                let toml::Value::Table(e) = value else {
                    return Err(ProjectError(format!("{} is a table: [editions.{}]", at, edition)));
                };
                unknown(&at, e, &EDITION_FIELDS)?;
                let title = words(&at, e, "title", true)?;
                let link = words(&at, e, "link", false)?;
                let notes = words(&at, e, "notes", false)?;
                let mut links = vec![];
                match e.get("links") {
                    None => {}
                    Some(toml::Value::Table(l)) => {
                        for (under, link) in l {
                            let toml::Value::String(link) = link else {
                                return Err(ProjectError(format!("{}: links.{} is an address in quotes", at, under)));
                            };
                            links.push((under.clone(), link.clone()));
                        }
                    }
                    Some(_) => return Err(ProjectError(format!("{}: links is a table of addresses, by section", at))),
                }
                for l in [&link, &notes].into_iter().chain(links.iter().map(|(_, l)| l)) {
                    if !l.is_empty() {
                        template(&at, l)?;
                    }
                }
                editions.insert(edition.clone(), Edition { name: edition.clone(), title, link, notes, links });
            }
        }
        Some(_) => return Err(ProjectError(format!("{}: editions is a table: [editions.NAME]", shown))),
    }
    let default = words(&shown, &data, "default", !noted)?;
    if !default.is_empty() && !editions.contains_key(&default) {
        return Err(ProjectError(format!("{}: the default edition, {}, is not among its editions", shown,
            text::repr(&default))));
    }
    Ok(Work { code: code.to_string(), name, system, default, editions, family, noted })
}

static CODE: OnceLock<Regex> = OnceLock::new();

/// Whether a word is written as a document's code is: USC26, PL114-113, RCW@2023.
pub fn looks_like_code(word: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    regex(&R, r"^[A-Za-z][A-Za-z0-9_-]*(?:@[A-Za-z0-9_.-]+)?$").is_match(word)
}

/// A document's code, and the edition after an `@`.
pub fn split_edition(word: &str) -> (&str, &str) {
    word.split_once('@').unwrap_or((word, ""))
}

/// A place in a document, with the edition it is in. A place in a law set out in the notes of a
/// section has that section as its host.
#[derive(Clone, Debug)]
pub struct Place<'a> {
    pub work: &'a Work,
    pub code: String,
    pub edition: Option<&'a Edition>,
    pub address: Option<Address>,
    pub host: Option<Box<Place<'a>>>,
}

impl Place<'_> {
    /// Where the place is published, or "" where nothing says.
    pub fn url(&self) -> String {
        if self.work.noted {
            let Some(host) = &self.host else { return String::new() };
            let Some(edition) = host.edition else { return String::new() };
            let section = host.address.as_ref().map(|a| Address { section: a.section.clone(), path: vec![] });
            let link = if edition.notes.is_empty() { &edition.link } else { &edition.notes };
            return fill(link, host.work.system, section.as_ref());
        }
        let Some(edition) = self.edition else { return String::new() };
        let mut link = &edition.link;
        if let Some(a) = &self.address {
            let under = |part: &str| a.section == part || a.section.strip_prefix(part)
                .map(|r| r.starts_with(['.', '-'])).unwrap_or(false);
            if let Some((_, l)) = edition.links.iter().filter(|(p, _)| under(p)).max_by_key(|(p, _)| p.len()) {
                link = l;
            }
        }
        fill(link, self.work.system, self.address.as_ref())
    }

    /// The place as it is cited: USC26 62(a), PL114-113 205(c).
    pub fn written(&self) -> String {
        match &self.address {
            Some(a) => format!("{} {}", self.code, self.work.system.write(a)),
            None => self.code.clone(),
        }
    }
}

/// A link with the address filled in. A link that needs a section has none where there is no
/// address; a fragment that points at a subdivision is left off where there is none.
pub fn fill(link: &str, system: System, address: Option<&Address>) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let r = regex(&R, r"\{([^{}]*)\}");
    if address.is_none() && r.is_match(link) {
        return String::new();
    }
    let empty = Address { section: String::new(), path: vec![] };
    let a = address.unwrap_or(&empty);
    let link = match link.split_once('#') {
        Some((page, fragment)) if a.path.is_empty() && fragment.contains("{path") => page,
        _ => link,
    };
    let parts: Vec<&str> = a.section.split(['.', '-']).collect();
    let out = r.replace_all(link, |m: &regex::Captures| match &m[1] {
        "section" => a.section.clone(),
        "path" => system.write_path(&a.path),
        "path|_" => a.path.join("_"),
        n => n.parse::<usize>().ok().and_then(|i| parts.get(i.wrapping_sub(1))).map(|s| s.to_string()).unwrap_or_default(),
    });
    out.strip_suffix('#').unwrap_or(&out).to_string()
}

/// Text as it is compared: lower case letters and digits only, so that spacing, punctuation and
/// how a line breaks do not count.
pub fn norm(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

/// A section of an edition as the project keeps its text, in documents/CODE/EDITION/SECTION.json;
/// None where it keeps none of that edition, Some(None) where it keeps the edition but not that
/// section.
pub fn indexed(root: &Path, code: &str, edition: &str, section: &str) -> Option<Option<serde_json::Value>> {
    let dir = root.join(DIRECTORY).join(code).join(edition);
    if !fs::exists(&dir) {
        return None;
    }
    let text = fs::read_to_string(&dir.join(format!("{}.json", section))).ok();
    Some(text.and_then(|t| serde_json::from_str(&t).ok()))
}

/// The paragraphs of a section at a subdivision or under it, a heading's and flush text's among
/// them: each paragraph says the subdivision it is in.
pub fn under<'a>(section: &'a serde_json::Value, path: &[String]) -> Vec<&'a serde_json::Value> {
    let paras = section["paras"].as_array().map(|p| p.as_slice()).unwrap_or(&[]);
    paras.iter().filter(|p| {
        let (at, _) = parenthesized(p["c"].as_str().unwrap_or(""));
        at.len() >= path.len() && at[..path.len()] == *path
    }).collect()
}

/// The text the project keeps of a place, as markdown: a paragraph to a line, headings strong.
/// None where it keeps none, or the place is not one it keeps text of.
pub fn provision(place: &Place, root: &Path) -> Option<String> {
    if place.work.noted {
        // the notes that name the law, under the section that sets it out
        let host = place.host.as_ref()?;
        let (edition, address) = (host.edition?, host.address.as_ref()?);
        let section = indexed(root, &host.code, &edition.name, &address.section)??;
        let law = place.code.trim_start_matches(&place.work.code);
        let notes: Vec<String> = section["notes"].as_array()?.iter()
            .filter(|n| n["pl"].as_array().map(|pl| pl.iter().any(|l| l == law)).unwrap_or(false))
            .map(|n| format!("**{}**\n\n{}", n["h"].as_str().unwrap_or(""), n["t"].as_str().unwrap_or("").replace('\n', "\n\n")))
            .collect();
        return (!notes.is_empty()).then(|| notes.join("\n\n"));
    }
    let (Some(edition), Some(address)) = (place.edition, &place.address) else { return None };
    let section = indexed(root, &place.code, &edition.name, &address.section)??;
    let at = under(&section, &address.path);
    if at.is_empty() {
        return None;
    }
    let mut out = vec![];
    if address.path.is_empty() {
        if let Some(title) = section["title"].as_str() {
            out.push(title.to_string());
        }
    }
    for p in at {
        let text = p["t"].as_str().unwrap_or("");
        out.push(if p["h"].as_u64() == Some(1) { format!("**{}**", text) } else { text.to_string() });
    }
    Some(out.join("\n\n"))
}

/// What checking a cite against the text found.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Found {
    /// the words are at the place, or the place is there and no words are quoted
    Bears,
    /// the section has no such subdivision
    NoSubdivision,
    /// the words are in the section, not at the subdivision
    Elsewhere,
    /// the words are not in the section's text as kept: perhaps in a table or a note it does not keep
    NotInText,
    /// the project keeps no text of the section whose words a cite quotes
    NoSection,
    /// nothing to check against: a document or edition whose text is not kept, a public law as
    /// the notes set it out, a document as a whole
    Unchecked,
}

impl Found {
    pub fn describe(&self) -> &'static str {
        match self {
            Found::Bears => "found where they cite",
            Found::NoSubdivision => "cite a subdivision the section does not have",
            Found::Elsewhere => "quote words found in the section, not at the subdivision cited",
            Found::NotInText => "quote words not in the section's text as kept (a table or a note, perhaps)",
            Found::NoSection => "quote a section whose text is not kept in documents/",
            Found::Unchecked => "cite what no text is kept of, quoting nothing of it, or another edition or document",
        }
    }
}

/// A public law, as the notes under a section set it out, checked against the notes kept of it:
/// those that name it, then the rest.
fn check_noted(p: &Place, root: &Path, words: &str) -> (Found, String) {
    let unchecked = (Found::Unchecked, String::new());
    let Some(host) = &p.host else { return unchecked };
    let (Some(edition), Some(address)) = (host.edition, &host.address) else { return unchecked };
    let Some(kept) = indexed(root, &host.code, &edition.name, &address.section) else { return unchecked };
    let shown = format!("{}@{} {}", host.code, edition.name, address.section);
    let Some(notes) = kept.as_ref().and_then(|s| s["notes"].as_array()) else {
        return (Found::NoSection, format!("the notes under {} are not kept in {}", shown, DIRECTORY));
    };
    let law = p.code.trim_start_matches(&p.work.code);
    let written = format!("Pub. L. {}", law);
    let (naming, rest): (Vec<&serde_json::Value>, Vec<&serde_json::Value>) = notes.iter()
        .partition(|n| n["pl"].as_array().map(|pl| pl.iter().any(|l| l == law)).unwrap_or(false));
    if naming.is_empty() {
        return (Found::NoSubdivision, format!("the notes under {} do not name {}", shown, written));
    }
    let n = norm(words);
    let has = |ns: &[&serde_json::Value]| ns.iter().any(|x| norm(x["t"].as_str().unwrap_or("")).contains(&n));
    if n.is_empty() || has(&naming) {
        return (Found::Bears, String::new());
    }
    if has(&rest) {
        return (Found::Elsewhere, format!("the notes under {} say {}, but not where they name {}", shown,
            text::repr(words), written));
    }
    (Found::NotInText, format!("the notes under {} that name {} do not say {}", shown, written, text::repr(words)))
}

/// A cite checked against the text the project keeps of the place it names.
pub fn check(place: Option<&Place>, root: &Path, words: &str) -> (Found, String) {
    let unchecked = (Found::Unchecked, String::new());
    let Some(p) = place else { return unchecked };
    if p.work.noted {
        return check_noted(p, root, words);
    }
    let (Some(edition), Some(address), false) = (p.edition, &p.address, p.work.noted) else { return unchecked };
    let Some(kept) = indexed(root, &p.code, &edition.name, &address.section) else { return unchecked };
    let shown = format!("{}@{} {}", p.code, edition.name, address.section);
    let Some(section) = kept else {
        // a place named without words points at law; only words quoted from it need its text
        if norm(words).is_empty() {
            return unchecked;
        }
        return (Found::NoSection, format!("{} is not kept in {}", shown, DIRECTORY));
    };
    let at = under(&section, &address.path);
    if at.is_empty() {
        return (Found::NoSubdivision, format!("{} has no {}", shown, p.work.system.write_path(&address.path)));
    }
    let n = norm(words);
    if n.is_empty() || at.iter().map(|q| norm(q["t"].as_str().unwrap_or(""))).collect::<String>().contains(&n) {
        return (Found::Bears, String::new());
    }
    let whole: String = under(&section, &[]).iter().map(|q| norm(q["t"].as_str().unwrap_or(""))).collect();
    if whole.contains(&n) {
        return (Found::Elsewhere, format!("{} says {}, but not at {}", shown, text::repr(words),
            p.work.system.write_path(&address.path)));
    }
    (Found::NotInText, format!("{} does not say {} in the text kept of it", shown, text::repr(words)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reads(system: System, word: &str, section: &str, path: &[&str], rest: &str) {
        let (a, r) = system.read(word).unwrap_or_else(|| panic!("{} does not read {}", system.name(), word));
        let p: Vec<&str> = a.path.iter().map(|p| p.as_str()).collect();
        assert_eq!((a.section.as_str(), p, r), (section, path.to_vec(), rest), "{}", word);
    }

    #[test]
    fn labels_as_each_system_reads_them() {
        reads(System::Usc, "24(c)(1)", "24", &["c", "1"], "");
        reads(System::Usc, "152(b)(3)(A)-cut", "152", &["b", "3", "A"], "-cut");
        reads(System::Usc, "45AA(b)", "45AA", &["b"], "");
        reads(System::Usc, "45Q(a)(1)-(2)", "45Q", &["a", "1"], "-(2)");
        reads(System::Usc, "11(b)-1993-2017", "11", &["b"], "-1993-2017");
        assert_eq!(System::Usc.read("not-settled"), None);
        assert_eq!(System::Usc.read("31.3402(f)(3)-1(a)"), None);
        assert_eq!(System::Usc.read("8.37.020"), None);

        reads(System::Rcw, "84.36.381(5)(b)(ii)-2020-2026", "84.36.381", &["5", "b", "ii"], "-2020-2026");
        reads(System::Rcw, "82.04.4284(1)", "82.04.4284", &["1"], "");
        reads(System::Rcw, "82A.04.030", "82A.04.030", &[], "");
        assert_eq!(System::Rcw.read("82.29A-dated-exemptions"), None);
        assert_eq!(System::Rcw.read_part("82.29A").map(|a| a.section), Some("82.29A".into()));

        reads(System::Wac, "296-128-535(1)(c)(i)-large", "296-128-535", &["1", "c", "i"], "-large");
        reads(System::Wac, "192-510-060(1)", "192-510-060", &["1"], "");

        reads(System::Cfr, "778.113(b)-weekly", "778.113", &["b"], "-weekly");
        reads(System::Cfr, "541.600(a)-basis", "541.600", &["a"], "-basis");
        assert_eq!(System::Cfr.read("salary-tested"), None);

        reads(System::Treasreg, "31.3402(f)(3)-1(a)", "31.3402(f)(3)-1", &["a"], "");
        reads(System::Treasreg, "301.7701-4(c)(1)-classes", "301.7701-4", &["c", "1"], "-classes");
        reads(System::Treasreg, "31.6302-1", "31.6302-1", &[], "");

        reads(System::Dotted, "5.38.040.A.4", "5.38.040", &["A", "4"], "");
        reads(System::Dotted, "5.55.040.D.1-literal", "5.55.040", &["D", "1"], "-literal");
        reads(System::Dotted, "8.37.020-engaged", "8.37.020", &[], "-engaged");
        reads(System::Dotted, "4A.500.100.B.1", "4A.500.100", &["B", "1"], "");
        reads(System::Dotted, "4.35.020.B.10-public", "4.35.020", &["B", "10"], "-public");
        assert_eq!(System::Dotted.read_part("4A.500").map(|a| a.section), Some("4A.500".into()));

        reads(System::Numbered, "70-050(1)(a)", "70-050", &["1", "a"], "");
        reads(System::Numbered, "5-013(4)(b)", "5-013", &["4", "b"], "");

        assert_eq!(System::Plain.read("1"), None);
        assert_eq!(relative("(b)(2)(i)").map(|(p, r)| (p, r.to_string())),
                   Some((vec!["b".into(), "2".into(), "i".into()], String::new())));
        assert_eq!(relative("alone"), None);
    }

    #[test]
    fn links_filled() {
        let a = Address { section: "62".into(), path: vec!["a".into(), "1".into()] };
        let cornell = "https://www.law.cornell.edu/uscode/text/26/{section}#{path|_}";
        assert_eq!(fill(cornell, System::Usc, Some(&a)), "https://www.law.cornell.edu/uscode/text/26/62#a_1");
        let section = Address { section: "62".into(), path: vec![] };
        assert_eq!(fill(cornell, System::Usc, Some(&section)), "https://www.law.cornell.edu/uscode/text/26/62");
        assert_eq!(fill(cornell, System::Usc, None), "");
        let ecfr = "https://www.ecfr.gov/current/title-26/section-{section}#p-{section}{path}";
        let whole = Address { section: "31.6302-1".into(), path: vec![] };
        assert_eq!(fill(ecfr, System::Treasreg, Some(&whole)), "https://www.ecfr.gov/current/title-26/section-31.6302-1");
        let reg = Address { section: "31.6302-1".into(), path: vec!["b".into(), "2".into()] };
        assert_eq!(fill(ecfr, System::Treasreg, Some(&reg)),
                   "https://www.ecfr.gov/current/title-26/section-31.6302-1#p-31.6302-1(b)(2)");
        let ors = Address { section: "316.162".into(), path: vec!["2".into()] };
        assert_eq!(fill("https://www.oregonlegislature.gov/bills_laws/ors/ors{1}.html", System::Cfr, Some(&ors)),
                   "https://www.oregonlegislature.gov/bills_laws/ors/ors316.html");
        assert_eq!(fill("https://www.irs.gov/pub/irs-pdf/p15t.pdf", System::Plain, None),
                   "https://www.irs.gov/pub/irs-pdf/p15t.pdf");
    }
}
