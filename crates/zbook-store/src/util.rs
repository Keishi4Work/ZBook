//! Đồ dùng chung: giờ, savepoint, so đường dẫn, ghi file nguyên tử.

use crate::error::{Error, Result};
use rusqlite::{Connection, OptionalExtension, Params, Row};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use unicode_normalization::UnicodeNormalization;

/// Mili giây Unix, đơn vị giờ của mọi bảng.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Savepoint tự hoàn lại khi bị bỏ giữa chừng (lỗi hoặc panic). Lồng được trong giao dịch gộp của luồng ghi.
pub(crate) struct Savepoint<'c> {
    conn: &'c Connection,
    done: bool,
}

impl<'c> Savepoint<'c> {
    pub(crate) fn begin(conn: &'c Connection) -> Result<Self> {
        conn.prepare_cached("SAVEPOINT zb")?.execute([])?;
        Ok(Self { conn, done: false })
    }

    pub(crate) fn commit(mut self) -> Result<()> {
        self.conn.prepare_cached("RELEASE zb")?.execute([])?;
        self.done = true;
        Ok(())
    }
}

impl Drop for Savepoint<'_> {
    fn drop(&mut self) {
        if !self.done {
            // SQLite có thể đã tự hoàn lại cả giao dịch (hết đĩa); khi đó hai lệnh này báo lỗi vô hại.
            let _ = self.conn.execute_batch("ROLLBACK TO zb; RELEASE zb;");
        }
    }
}

/// Chạy `f` trong một savepoint: hoặc ghi hết, hoặc không ghi gì.
pub(crate) fn atomic<T>(conn: &Connection, f: impl FnOnce() -> Result<T>) -> Result<T> {
    let sp = Savepoint::begin(conn)?;
    let out = f()?;
    sp.commit()?;
    Ok(out)
}

pub(crate) fn exec(conn: &Connection, sql: &str, params: impl Params) -> Result<usize> {
    Ok(conn.prepare_cached(sql)?.execute(params)?)
}

/// Dòng đầu tiên, nếu có.
pub(crate) fn first<T>(
    conn: &Connection,
    sql: &str,
    params: impl Params,
    f: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Option<T>> {
    Ok(conn.prepare_cached(sql)?.query_row(params, f).optional()?)
}

pub(crate) fn all<T>(
    conn: &Connection,
    sql: &str,
    params: impl Params,
    f: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut stmt = conn.prepare_cached(sql)?;
    let rows = stmt.query_map(params, f)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Kết nối đọc có `zbook.db` gắn dưới tên `u`; kết nối ghi của `db-user` thì nó là `main`.
/// Chỉ bảng `meta` trùng tên ở hai DB nên chỉ chỗ đó cần phân biệt.
pub(crate) fn user_schema(conn: &Connection) -> &'static str {
    if conn.is_readonly("u").is_ok() {
        "u"
    } else {
        "main"
    }
}

/// Đường dẫn sạch để cất: bỏ `\\?\` và dấu phân cách cuối, giữ nguyên hoa thường.
pub fn clean_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    let s = match s.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned(),
    };
    let trimmed = s.trim_end_matches(['/', '\\']);
    // Giữ `C:\` và `/`
    if trimmed.is_empty() || trimmed.ends_with(':') {
        s
    } else {
        trimmed.to_owned()
    }
}

/// Khóa để so hai đường dẫn. NTFS không phân biệt hoa thường, hệ file của Linux thì có.
pub fn path_key(path: &str) -> String {
    path_key_for(path, cfg!(windows))
}

pub(crate) fn path_key_for(path: &str, windows: bool) -> String {
    let clean = clean_path(Path::new(path));
    if windows {
        clean.replace('/', "\\").to_lowercase()
    } else {
        clean
    }
}

/// `note.path_key`: `rel_path` viết thường theo Unicode, dấu phân cách là `/`. Như nhau trên mọi hệ,
/// để thư mục note chép sang Windows không sinh hai note trùng tên. NFC, vì tên từ macOS thường là NFD.
pub fn note_key(rel_path: &str) -> String {
    rel_path.replace('\\', "/").to_lowercase().nfc().collect()
}

/// Ghi file qua file tạm cùng thư mục rồi đổi tên: người đọc thấy bản cũ hoặc bản mới, không thấy bản dở.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = tmp_beside(path);
    let write = || -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    write().map_err(|source| {
        let _ = fs::remove_file(&tmp);
        Error::Io {
            path: path.to_owned(),
            source,
        }
    })
}

pub(crate) fn tmp_beside(path: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".~zbook-");
    name.push(uuid::Uuid::new_v4().simple().to_string());
    name.push(".tmp");
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paths_compare_without_case() {
        let k = |p| path_key_for(p, true);
        assert_eq!(k(r"C:\Sách\ĐẠI SỐ.pdf"), k(r"c:/sách/Đại Số.PDF"));
        assert_eq!(k(r"\\?\C:\a\b\"), k(r"C:\A\B"));
        assert_eq!(k(r"\\?\UNC\may\o\a"), k(r"\\MAY\o\A"));
        assert_eq!(k(r"C:\"), r"c:\");
        assert_ne!(k(r"C:\a"), k(r"C:\á"));
        // Hệ file của Linux phân biệt hoa thường.
        assert_ne!(path_key_for("/a/B", false), path_key_for("/a/b", false));
        assert_eq!(path_key_for("/a/b/", false), "/a/b");
        assert_eq!(path_key_for("/", false), "/");
    }

    #[test]
    fn note_keys_are_the_same_everywhere() {
        assert_eq!(note_key(r"Con\Ghi Chú.MD"), "con/ghi chú.md");
        assert_eq!(note_key("ĐẠO HÀM.md"), "đạo hàm.md");
        assert_eq!(note_key("Ghi chu\u{301}.md"), "ghi chú.md");
    }

    #[test]
    fn nested_savepoints_roll_back_only_their_own_work() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE t(x)").unwrap();
        let add = |x: i64| exec(&c, "INSERT INTO t VALUES(?1)", [x]);
        atomic(&c, || {
            add(1)?;
            let inner: Result<()> = atomic(&c, || {
                add(2)?;
                Err(Error::Closed)
            });
            assert!(inner.is_err());
            atomic(&c, || add(3))?;
            Ok(())
        })
        .unwrap();
        assert!(c.is_autocommit());
        let sum: i64 = c
            .query_row("SELECT sum(x) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(sum, 4);
    }
}
