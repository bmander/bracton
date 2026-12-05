//! The interpreter for the form beside the title, as a WebAssembly module the browser runs.
//!
//! site/engine.js hands it the text of each file it reads (the rules, what was published that
//! they rest on, and bracton.toml), by path under /title26, and then asks it questions: each a
//! request to `bracton::form::ask`, as JSON. Strings cross as UTF-8 bytes in the module's memory:
//! the page asks for room with `alloc`, writes, and reads an answer from `out_ptr` and `out_len`.

use std::cell::RefCell;
use std::path::Path;
use std::sync::Once;

pub const ROOT: &str = "/title26";

thread_local! {
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Before the first file or question: files are read only from those handed over, and a panic
/// leaves what it says as the answer.
fn begin() {
    static BEGUN: Once = Once::new();
    BEGUN.call_once(|| {
        bracton::fs::use_memory(Default::default());
        std::panic::set_hook(Box::new(|info| answer(&info.to_string())));
    });
}

fn text(ptr: *const u8, len: usize) -> String {
    if len == 0 {
        return String::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    String::from_utf8_lossy(bytes).into_owned()
}

fn answer(text: &str) {
    OUT.with(|o| *o.borrow_mut() = text.as_bytes().to_vec());
}

/// Room for `len` bytes, for the page to write a string into.
#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut v: Vec<u8> = Vec::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Give back what `alloc` gave.
///
/// # Safety
/// `ptr` and `len` must be as `alloc` gave and was asked for.
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

/// A file the interpreter may read: its path under the root, and its text.
#[no_mangle]
pub extern "C" fn add_file(path: *const u8, path_len: usize, body: *const u8, body_len: usize) {
    begin();
    bracton::fs::add_file(Path::new(ROOT).join(text(path, path_len)), text(body, body_len));
}

/// Ask: the request is JSON, as `bracton::form::ask` takes it. 0 if the answer is the result, 1
/// if it says what went wrong.
#[no_mangle]
pub extern "C" fn ask(request: *const u8, len: usize) -> u32 {
    begin();
    match bracton::form::ask(Path::new(ROOT), &text(request, len)) {
        Ok(out) => {
            answer(&out);
            0
        }
        Err(e) => {
            answer(&e);
            1
        }
    }
}

/// Where the last answer is, and how long.
#[no_mangle]
pub extern "C" fn out_ptr() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn out_len() -> usize {
    OUT.with(|o| o.borrow().len())
}
