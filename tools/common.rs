//! What the tools that copy tables out of PDFs share: stopping with a message, and pdftotext.

use std::process::Command;

pub fn fail(text: String) -> ! {
    eprintln!("{}", text);
    std::process::exit(1)
}

/// The text of a PDF, laid out as it is on the page: of page `n` only, or of all of it.
pub fn pdf_text(pdf: &str, page: Option<u32>) -> String {
    let mut command = Command::new("pdftotext");
    command.arg("-layout");
    if let Some(n) = page {
        command.args(["-f", &n.to_string(), "-l", &n.to_string()]);
    }
    let out = command.args([pdf, "-"]).output().unwrap_or_else(|e| fail(format!("pdftotext: {}", e)));
    if !out.status.success() {
        fail(format!("pdftotext: {}", String::from_utf8_lossy(&out.stderr)));
    }
    String::from_utf8_lossy(&out.stdout).into_owned()
}
