//! Where something was written, and what is said about it.
//!
//! A place reads as it always did, `fica.brac:12`, and a message about it as `fica.brac:12: text`.
//! Both print as text; a place also keeps its file, so that nothing has to work out which
//! `fica.brac` was meant.

use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A line of a file; or, where there is no file, words that say where, such as "the form".
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Where {
    pub path: Option<Rc<PathBuf>>,
    pub line: usize, // from 1
    text: Rc<str>,
}

impl Where {
    pub fn at(path: &Path, line: usize) -> Where {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        Where { path: Some(Rc::new(path.to_path_buf())), line, text: format!("{}:{}", name, line).into() }
    }

    /// Words for a place that is not in a file.
    pub fn words(text: &str) -> Where {
        Where { path: None, line: 0, text: text.into() }
    }

    pub fn in_file(&self) -> bool {
        self.path.is_some()
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for Where {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// A message about a place: a warning, say. `place` is None if the place is not in a file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Said {
    pub place: Option<Where>,
    pub text: String, // the message without its place
    full: String,
}

impl Said {
    pub fn new(place: &Where, text: impl Into<String>) -> Said {
        let text = text.into();
        let full = format!("{}: {}", place, text);
        if place.in_file() {
            Said { place: Some(place.clone()), text, full }
        } else {
            Said { place: None, text: full.clone(), full }
        }
    }

    /// A message of no place.
    pub fn plain(text: impl Into<String>) -> Said {
        let text = text.into();
        Said { place: None, full: text.clone(), text }
    }

    pub fn as_str(&self) -> &str {
        &self.full
    }
}

impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.full)
    }
}
