//! Tải PDFium đã ghim, kiểm SHA-256 rồi đặt thư viện và `licenses-pdfium/` vào một thư mục. Đổi bản thì đổi cả `ci.yml`.

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;

const RELEASE: &str =
    "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8230";

struct Build {
    archive: &'static str,
    sha256: &'static str,
    library: &'static str,
}

const LINUX: Build = Build {
    archive: "pdfium-linux-x64.tgz",
    sha256: "c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8",
    library: "lib/libpdfium.so",
};

const WINDOWS: Build = Build {
    archive: "pdfium-win-x64.tgz",
    sha256: "87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa",
    library: "bin/pdfium.dll",
};

pub fn run(system: &str, into: &Path) -> Result<()> {
    let build = match system {
        "linux" => LINUX,
        "windows" => WINDOWS,
        other => bail!("chưa ghim PDFium cho {other:?}. Dùng: linux, windows"),
    };
    std::fs::create_dir_all(into).with_context(|| into.display().to_string())?;
    let work = into.join(".pdfium-tai");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir(&work)?;
    let done = fetch(&build, &work, into);
    std::fs::remove_dir_all(&work)?;
    done
}

fn fetch(build: &Build, work: &Path, into: &Path) -> Result<()> {
    let archive = work.join(build.archive);
    let url = format!("{RELEASE}/{}", build.archive);
    call(
        Command::new("curl")
            .args(["-sSfL", "--retry", "3", "-o"])
            .arg(&archive)
            .arg(url),
    )?;
    let got: String = Sha256::digest(std::fs::read(&archive)?)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    ensure!(
        got == build.sha256,
        "{}: SHA-256 là {got}, không phải bản đã ghim",
        build.archive
    );
    call(
        Command::new("tar")
            .arg("xzf")
            .arg(build.archive)
            .current_dir(work),
    )?;
    let library = work.join(build.library);
    let name = library.file_name().context("tên thư viện")?;
    std::fs::rename(&library, into.join(name))?;
    // Phân phối kèm PDFium thì phải kèm giấy phép của nó và các thư viện bên trong
    let licenses = into.join("licenses-pdfium");
    std::fs::create_dir_all(&licenses)?;
    std::fs::rename(work.join("LICENSE"), licenses.join("LICENSE"))?;
    for file in std::fs::read_dir(work.join("licenses"))? {
        let file = file?;
        std::fs::rename(file.path(), licenses.join(file.file_name()))?;
    }
    println!("{}", into.join(name).display());
    Ok(())
}

fn call(cmd: &mut Command) -> Result<()> {
    let status = cmd
        .status()
        .with_context(|| format!("không chạy được {cmd:?}"))?;
    ensure!(status.success(), "{cmd:?}: {status}");
    Ok(())
}
