//! bracton: who owes whom what, and why.

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let code = std::panic::catch_unwind(|| bracton::threads::deep(move || {
        let stdout = std::io::stdout();
        let stderr = std::io::stderr();
        bracton::cli::main(&argv, &mut stdout.lock(), &mut stderr.lock())
    }))
    .unwrap_or(1);
    std::process::exit(code);
}
