//! Mọi kiểm tra trước khi push. GitHub Actions chạy đúng lệnh này, nên xanh ở đây thì ở đó cũng xanh.

use anyhow::{Context, Result, bail, ensure};
use std::process::Command;

/// Lõi, không được dính `gpui` (`CLAUDE.md`).
const CORE: &[&str] = &[
    "zbook-core",
    "zbook-platform",
    "zbook-store",
    "zbook-pdf",
    "zbook-ingest",
    "zbook-ai",
    "zbook-audio",
];
/// Code của mình, khác với `vendor/`.
const OURS: &[&str] = &["zbook-ui", "zbook", "xtask"];

pub fn run() -> Result<()> {
    if std::env::var_os("ZBOOK_PDFIUM").is_none() {
        eprintln!("Chưa đặt ZBOOK_PDFIUM: test PDF và OCR sẽ tự bỏ qua.");
    }
    let ours: Vec<&str> = CORE.iter().chain(OURS).flat_map(|c| ["-p", c]).collect();
    cargo(&[&["fmt"], &ours[..], &["--check"]].concat())?;
    for name in CORE {
        no_gpui(name)?;
    }
    crate::gen_theme::run(true)?;
    crate::eval::run(["--dry-run".to_owned()]).map_err(anyhow::Error::msg)?;
    cargo(
        &[
            &["clippy"],
            &ours[..],
            &["--all-targets", "--", "-D", "warnings"],
        ]
        .concat(),
    )?;
    cargo(&["test", "--workspace"])
}

fn cargo(args: &[&str]) -> Result<()> {
    eprintln!("\n$ cargo {}", args.join(" "));
    let status = Command::new("cargo").args(args).status()?;
    ensure!(status.success(), "hỏng ở: cargo {}", args[0]);
    Ok(())
}

fn no_gpui(name: &str) -> Result<()> {
    let out = Command::new("cargo")
        .args(["tree", "-p", name, "-e", "normal,build", "--prefix", "none"])
        .output()?;
    ensure!(out.status.success(), "cargo tree -p {name} hỏng");
    let tree = String::from_utf8(out.stdout).context("cargo tree")?;
    if let Some(line) = tree.lines().find(|l| l.starts_with("gpui")) {
        bail!("{name} kéo theo {line}");
    }
    Ok(())
}
