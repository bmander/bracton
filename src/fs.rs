//! Files, as the loader reads them: from the disk, or, where there is none (in a browser), from
//! texts handed over by path.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path, PathBuf};

thread_local! {
    static MEMORY: RefCell<Option<BTreeMap<PathBuf, String>>> = const { RefCell::new(None) };
}

/// From now on, on this thread, read files only from these texts, by path.
pub fn use_memory(files: BTreeMap<PathBuf, String>) {
    MEMORY.with(|m| *m.borrow_mut() = Some(files));
}

/// One more text to read, by path, on this thread, which from now on reads files only from the
/// texts handed over.
pub fn add_file(path: PathBuf, text: String) {
    MEMORY.with(|m| m.borrow_mut().get_or_insert_with(BTreeMap::new).insert(path, text));
}

fn in_memory<T>(f: impl FnOnce(&BTreeMap<PathBuf, String>) -> T) -> Option<T> {
    MEMORY.with(|m| m.borrow().as_ref().map(f))
}

pub fn read_to_string(path: &Path) -> io::Result<String> {
    if let Some(found) = in_memory(|files| files.get(path).cloned()) {
        return found.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound,
            format!("[Errno 2] No such file or directory: {}", crate::text::repr(&path.to_string_lossy()))));
    }
    std::fs::read_to_string(path).map_err(|e| describe(e, path))
}

/// An error as it reads: what went wrong, and the file.
fn describe(e: io::Error, path: &Path) -> io::Error {
    let p = crate::text::repr(&path.to_string_lossy());
    let text = match e.kind() {
        io::ErrorKind::NotFound => format!("[Errno 2] No such file or directory: {}", p),
        io::ErrorKind::PermissionDenied => format!("[Errno 13] Permission denied: {}", p),
        io::ErrorKind::IsADirectory => format!("[Errno 21] Is a directory: {}", p),
        _ => format!("{}: {}", e, p),
    };
    io::Error::new(e.kind(), text)
}

pub fn exists(path: &Path) -> bool {
    if let Some(found) = in_memory(|files| files.contains_key(path) || files.keys().any(|f| f.starts_with(path))) {
        return found;
    }
    path.exists()
}

pub fn is_file(path: &Path) -> bool {
    if let Some(found) = in_memory(|files| files.contains_key(path)) {
        return found;
    }
    path.is_file()
}

/// The files directly in a directory, in order of name.
pub fn files_in(dir: &Path) -> Vec<PathBuf> {
    if let Some(found) = in_memory(|files| {
        files.keys().filter(|f| f.parent() == Some(dir)).cloned().collect::<Vec<_>>()
    }) {
        return found;
    }
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|it| it.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_file()).collect())
        .unwrap_or_default();
    out.sort();
    out
}

/// A path written plainly: `.` and `..` worked out, without asking the disk.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The absolute path, its links followed as far as it exists.
pub fn resolve(path: &Path) -> PathBuf {
    let memory = MEMORY.with(|m| m.borrow().is_some());
    let absolute = if path.is_absolute() || memory {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(path)).unwrap_or_else(|_| path.to_path_buf())
    };
    if memory {
        return normalize(&absolute);
    }
    if let Ok(found) = std::fs::canonicalize(&absolute) {
        return found;
    }
    // the longest part that exists, and the rest as written
    let plain = normalize(&absolute);
    let mut head = plain.clone();
    let mut tail = vec![];
    while let Some(name) = head.file_name().map(|n| n.to_os_string()) {
        head.pop();
        tail.push(name);
        if let Ok(found) = std::fs::canonicalize(&head) {
            let mut out = found;
            for name in tail.iter().rev() {
                out.push(name);
            }
            return out;
        }
    }
    plain
}

pub fn write(path: &Path, text: &str) -> io::Result<()> {
    std::fs::write(path, text).map_err(|e| describe(e, path))
}
