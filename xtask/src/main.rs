use anyhow::{Result, anyhow, bail};

mod ci;
mod eval;
mod fetch_pdfium;
mod gen_theme;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("ci") => ci::run(),
        Some("gen-theme") => gen_theme::run(args.iter().any(|a| a == "--check")),
        Some("fetch-pdfium") => match &args[1..] {
            [system, into] => fetch_pdfium::run(system, into.as_ref()),
            _ => bail!("dùng: fetch-pdfium <linux|windows> <thư mục>"),
        },
        Some("eval") => eval::run(args.into_iter().skip(1)).map_err(|e| anyhow!(e)),
        other => bail!(
            "lệnh không có: {other:?}. Dùng: ci, eval, gen-theme [--check], fetch-pdfium <linux|windows> <thư mục>"
        ),
    }
}
