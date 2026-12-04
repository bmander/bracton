//! The editor grammar knows every word the language does.

mod common;

use bracton::{lang, types, values};
use common::*;
use serde_json::Value as Json;
use std::collections::BTreeSet;

fn grammar() -> std::path::PathBuf {
    root().join("editors").join("vscode").join("syntaxes").join("bracton.tmLanguage.json")
}

fn patterns(node: &Json, out: &mut Vec<String>) {
    match node {
        Json::Object(map) => {
            for (key, value) in map {
                match value {
                    Json::String(s) if ["match", "begin", "end"].contains(&key.as_str()) => out.push(s.clone()),
                    _ => patterns(value, out),
                }
            }
        }
        Json::Array(items) => items.iter().for_each(|item| patterns(item, out)),
        _ => {}
    }
}

#[test]
fn every_word_is_in_the_grammar() {
    let text = std::fs::read_to_string(grammar()).unwrap();
    let mut found = vec![];
    patterns(&serde_json::from_str(&text).unwrap(), &mut found);
    let word = regex::Regex::new(r"[a-z_]+").unwrap();
    let known: BTreeSet<&str> = found.iter().flat_map(|p| word.find_iter(p).map(|m| m.as_str())).collect();
    let functions: Vec<&str> = values::FUNCTIONS.iter().map(|(n, _)| *n).collect();
    let kinds: Vec<&str> = types::KINDS.iter().map(|(k, _)| *k).collect();
    for (what, words) in [("reserved word", lang::RESERVED), ("aggregate", &lang::AGGREGATES[..]),
                          ("function", &functions[..]), ("type", &kinds[..])] {
        let missing: BTreeSet<&str> = words.iter().copied().filter(|w| !known.contains(w)).collect();
        let missing: Vec<&str> = missing.into_iter().collect();
        assert!(missing.is_empty(), "the grammar does not know the {}(s) {}", what, missing.join(", "));
    }
}
