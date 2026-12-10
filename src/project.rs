//! A project: the directory that holds bracton.toml, and every directory below it.
//!
//! ```text
//! use rules.fica
//! ```
//!
//! means rules/fica.brac under the project's root, from any file in the project. Nothing is
//! searched for: a name is one file. A file outside any project is used by its path, in quotes.
//!
//! bracton.toml says what the project is. Every field is required, and no others are known:
//!
//! ```text
//! name = "payroll"                     # a name, as names are written in the language
//! description = "What the firm owes"   # one line, for people
//! bracton = "0.1"                      # the version of the language its files are written in
//! ```
//!
//! The documents its files cite are in documents/ beside it, one file each (see `cite`).

use crate::{cite, fs, names, text, VERSION};
use std::path::{Path, PathBuf};

pub const MARKER: &str = "bracton.toml";
pub const SUFFIX: &str = ".brac";
pub const FIELDS: [&str; 3] = ["name", "description", "bracton"];

#[derive(Debug)]
pub struct ProjectError(pub String);

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub root: PathBuf,
    pub name: String,
    pub description: String,
    pub bracton: String, // "0.1": the language version the files are written in
    pub documents: cite::Registry,
}

pub fn is_name(text: &str) -> bool {
    !text.is_empty() && names::scan_name(text, 0) == text.len()
}

/// rules.fica as its parts, or None if it is not a name of names.
pub fn parts_of(name: &str) -> Option<Vec<String>> {
    let parts: Vec<String> = name.split('.').map(names::normal).collect();
    if parts.iter().all(|p| is_name(p)) {
        Some(parts)
    } else {
        None
    }
}

/// The one file a dotted name means, in the project with this root.
pub fn file(root: &Path, parts: &[String]) -> PathBuf {
    let mut path = root.to_path_buf();
    for p in &parts[..parts.len() - 1] {
        path.push(p);
    }
    path.push(format!("{}{}", parts[parts.len() - 1], SUFFIX));
    path
}

/// The nearest directory, from this one upward, that holds bracton.toml.
pub fn find_root(directory: &Path) -> Option<PathBuf> {
    let mut d = Some(directory);
    while let Some(dir) = d {
        if fs::is_file(&dir.join(MARKER)) {
            return Some(dir.to_path_buf());
        }
        d = dir.parent();
    }
    None
}

fn version(text: &str) -> Vec<u64> {
    text.split('.').take(2).map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn read(root: &Path) -> Result<Project, ProjectError> {
    let path = root.join(MARKER);
    let shown = path.display().to_string();
    let text = fs::read_to_string(&path).map_err(|e| ProjectError(e.to_string()))?;
    let data: toml::Table = toml::from_str(&text).map_err(|e| {
        let message = e.message().to_string();
        ProjectError(format!("{}: {}", shown, message.lines().next().unwrap_or("").trim()))
    })?;
    let mut unknown: Vec<&String> = data.keys().filter(|k| !FIELDS.contains(&k.as_str())).collect();
    unknown.sort();
    if !unknown.is_empty() {
        let names: Vec<&str> = unknown.iter().map(|s| s.as_str()).collect();
        return Err(ProjectError(format!("{}: {} {} not known here. The fields are {}.", shown, names.join(", "),
            if unknown.len() == 1 { "is" } else { "are" }, FIELDS.join(", "))));
    }
    let mut values = vec![];
    for field in FIELDS {
        match data.get(field) {
            Some(toml::Value::String(s)) if !text::strip(s).is_empty() => values.push(s.clone()),
            _ => return Err(ProjectError(format!("{}: {} is required, as text in quotes: {} = \"...\"", shown, field, field))),
        }
    }
    let (name, description, wanted) = (values[0].clone(), values[1].clone(), values[2].clone());
    if !is_name(&name) {
        return Err(ProjectError(format!("{}: name is a name as the language writes them, of letters, digits \
            and _; not {}", shown, text::repr(&name))));
    }
    let parts: Vec<&str> = wanted.split('.').collect();
    if parts.len() != 2 || !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        return Err(ProjectError(format!("{}: bracton is the version of the language, such as \"0.1\"; not {}",
            shown, text::repr(&wanted))));
    }
    if version(&wanted) > version(VERSION) {
        return Err(ProjectError(format!("{}: this project is written in Bracton {}, and this is Bracton {}",
            shown, wanted, VERSION)));
    }
    let documents = cite::Registry::read(root)?;
    Ok(Project { root: root.to_path_buf(), name, description, bracton: wanted, documents })
}
