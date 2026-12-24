//! Lệnh phụ của repo: `cargo xtask <lệnh>`.

mod eval;

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let done = match args.next().as_deref() {
        Some("eval") => eval::run(args),
        _ => Err(format!("Các lệnh có sẵn:\n{}", eval::USAGE)),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
