//! Tìm file chạy kèm (PDFium, Tesseract) theo cùng một thứ tự.

use std::path::{Path, PathBuf};

/// Kết quả tìm: biến môi trường trỏ sai thì báo, không lặng lẽ dùng bản khác.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    At(PathBuf),
    /// Biến môi trường có đặt nhưng file không tồn tại.
    BadOverride(PathBuf),
    Nowhere,
}

/// Thứ tự: biến môi trường, cạnh file exe, `runtime/<sub>/` cạnh file exe, rồi `../lib/zbook/` (bản cài trên Linux).
///
/// Bản debug tìm thêm `runtime/<sub>/` ở các thư mục cha của exe, để `cargo run` dùng được `runtime/` của repo.
/// Bản phát hành không làm vậy: thư mục cha có thể do người khác ghi được.
pub fn locate(env: &str, sub: &str, file: &str) -> Found {
    if let Some(p) = std::env::var_os(env).filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return if p.is_file() {
            Found::At(p)
        } else {
            Found::BadOverride(p)
        };
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_owned));
    match exe_dir.and_then(|dir| search(&dir, sub, file, cfg!(debug_assertions))) {
        Some(p) => Found::At(p),
        None => Found::Nowhere,
    }
}

fn search(exe_dir: &Path, sub: &str, file: &str, parents: bool) -> Option<PathBuf> {
    let nested = |dir: &Path| dir.join("runtime").join(sub).join(file);
    let mut candidates = vec![exe_dir.join(file), nested(exe_dir)];
    if let Some(prefix) = exe_dir.parent() {
        let lib = prefix.join("lib").join("zbook");
        candidates.extend([lib.join(file), lib.join(sub).join(file)]);
    }
    if parents {
        candidates.extend(exe_dir.ancestors().skip(1).map(nested));
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn looks_beside_exe_then_runtime() {
        let root = tempfile::tempdir().unwrap();
        let exe_dir = root.path().join("target/debug");
        let bundled = root.path().join("runtime/pdfium");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(&bundled).unwrap();
        fs::write(bundled.join("lib"), "").unwrap();

        assert_eq!(search(&exe_dir, "pdfium", "lib", false), None);
        assert_eq!(
            search(&exe_dir, "pdfium", "lib", true),
            Some(bundled.join("lib"))
        );

        fs::create_dir_all(exe_dir.join("runtime/pdfium")).unwrap();
        fs::write(exe_dir.join("runtime/pdfium/lib"), "").unwrap();
        assert_eq!(
            search(&exe_dir, "pdfium", "lib", true),
            Some(exe_dir.join("runtime/pdfium/lib"))
        );

        fs::write(exe_dir.join("lib"), "").unwrap();
        assert_eq!(
            search(&exe_dir, "pdfium", "lib", true),
            Some(exe_dir.join("lib"))
        );

        let installed = root.path().join("target/lib/zbook");
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join("lib"), "").unwrap();
        fs::remove_file(exe_dir.join("lib")).unwrap();
        fs::remove_dir_all(exe_dir.join("runtime")).unwrap();
        assert_eq!(
            search(&exe_dir, "pdfium", "lib", false),
            Some(installed.join("lib"))
        );
    }
}
