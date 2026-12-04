//! bracton: who owes whom what, and why.

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let code = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let stdout = std::io::stdout();
            let stderr = std::io::stderr();
            bracton::cli::main(&argv, &mut stdout.lock(), &mut stderr.lock())
        })
        .unwrap()
        .join()
        .unwrap_or(1);
    std::process::exit(code);
}
