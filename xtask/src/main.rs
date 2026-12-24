use anyhow::{Result, bail};

mod gen_theme;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("gen-theme") => gen_theme::run(args.iter().any(|a| a == "--check")),
        other => bail!("lệnh không có: {other:?}. Dùng: gen-theme [--check]"),
    }
}
