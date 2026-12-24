//! Khóa và giá trị lẻ trong `zbook.db.meta`. Ghi trên `db-user`, đọc ở đâu cũng được.

use crate::error::Result;
use crate::util::{exec, first, user_schema};
use rusqlite::Connection;

/// Người dùng đã tạm dừng OCR; còn hiệu lực qua lần mở sau.
pub const OCR_PAUSED: &str = "ocr_paused";
/// JSON các file đang nhập dở (07 mục 5, N1).
pub const PENDING_IMPORT: &str = "pending_import";
pub(crate) const STORE_UUID: &str = "store_uuid";

pub fn get(conn: &Connection, key: &str) -> Result<Option<String>> {
    let db = user_schema(conn);
    first(
        conn,
        &format!("SELECT value FROM {db}.meta WHERE key = ?1"),
        [key],
        |r| r.get(0),
    )
}

/// `None` là xóa khóa.
pub fn set(conn: &Connection, key: &str, value: Option<&str>) -> Result<()> {
    match value {
        Some(v) => exec(
            conn,
            "INSERT INTO main.meta(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, v),
        )?,
        None => exec(conn, "DELETE FROM main.meta WHERE key = ?1", [key])?,
    };
    Ok(())
}

pub fn ocr_paused(conn: &Connection) -> Result<bool> {
    Ok(get(conn, OCR_PAUSED)?.is_some())
}

pub fn set_ocr_paused(conn: &Connection, paused: bool) -> Result<()> {
    set(conn, OCR_PAUSED, paused.then_some("1"))
}

pub(crate) fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}
