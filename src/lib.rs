//! Bracton. Who owes whom what: facts and rules in, obligations with proofs out.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod check;
pub mod cite;
pub mod cli;
pub mod engine;
pub mod date;
pub mod form;
pub mod fs;
pub mod interview;
pub mod json;
pub mod lang;
pub mod lsp;
pub mod names;
pub mod num;
pub mod project;
pub mod proof;
pub mod serve;
pub mod text;
pub mod threads;
pub mod types;
pub mod values;
pub mod where_;
