//! Tên file note: hợp lệ trên cả Linux và Windows, không đè file có sẵn.

use std::io;
use std::path::{Path, PathBuf};

use unicode_normalization::UnicodeNormalization;

use super::fs::NoteFs;

/// Tiền tố mọi file phụ của app trong thư mục project; watcher bỏ qua chúng.
pub const AUX_PREFIX: &str = ".~zbook-";

/// Khóa so tên: NTFS coi "Ghi Chú" và "ghi chú" là một, và project có thể chuyển giữa hai hệ.
pub fn path_key(name: &str) -> String {
    name.nfc().flat_map(char::to_lowercase).collect()
}

/// Bỏ ký tự Windows cấm, tên dành riêng, khoảng trắng và dấu chấm ở cuối. `None` khi không còn gì.
pub fn sanitize(title: &str) -> Option<String> {
    let cleaned: String = title
        .nfc()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let mut name = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    // Linux giới hạn 255 byte; chừa chỗ cho " (123).md".
    while name.len() > 200 {
        name.pop();
    }
    let name = name.trim_start_matches('.').trim_end_matches(['.', ' ']);
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let stem = name.split('.').next().unwrap_or("").trim().to_uppercase();
    let numbered = |p: &str| {
        stem.strip_prefix(p)
            .is_some_and(|d| d.chars().count() == 1 && "123456789¹²³".contains(d))
    };
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered("COM")
        || numbered("LPT");
    Some(if reserved {
        format!("_{name}")
    } else {
        name.to_owned()
    })
}

/// Tên đã có trong thư mục hay chưa, không phân biệt hoa thường và cách dựng dấu.
pub fn taken(fs: &dyn NoteFs, dir: &Path, name: &str) -> io::Result<bool> {
    let key = path_key(name);
    Ok(fs.list(dir)?.iter().any(|(p, _)| {
        p.file_name()
            .is_some_and(|n| path_key(&n.to_string_lossy()) == key)
    }))
}

/// Các tên thử lần lượt: `a.md`, `a (2).md`, `a (3).md`…
pub fn candidates(path: &Path, first: u32) -> impl Iterator<Item = PathBuf> + use<> {
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    (first..10_000).map(move |n| {
        dir.join(if n <= 1 {
            format!("{stem}.md")
        } else {
            format!("{stem} ({n}).md")
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_hop_le_tren_ca_hai_he() {
        assert_eq!(
            sanitize("Chương 1: Xác suất?").as_deref(),
            Some("Chương 1 Xác suất")
        );
        assert_eq!(sanitize("con").as_deref(), Some("_con"));
        assert_eq!(sanitize("COM1.x").as_deref(), Some("_COM1.x"));
        assert_eq!(sanitize("..  "), None);
        assert_eq!(sanitize("a\nb").as_deref(), Some("a b"));
        assert!(sanitize(&"ế".repeat(300)).unwrap().len() <= 200);
        assert_eq!(path_key("Ghi Chú"), path_key("ghi chu\u{301}"));
    }
}
