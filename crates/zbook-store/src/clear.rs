//! Xóa dữ liệu học của một PDF theo từng loại người dùng chọn. File PDF, tên, chữ đã trích và các hash cũ
//! (liên kết trong ghi chú còn cần) không bị đụng tới.

use crate::error::{Error, Result};
use crate::util::{atomic, exec, first};
use rusqlite::Connection;
use zbook_core::DocId;

/// Những gì kho đang giữ về một PDF.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub highlights: u32,
    /// Đoạn từng đánh dấu còn vướng, kể cả đã rõ.
    pub stuck: u32,
    pub read_pages: u32,
    /// Có thời gian xem, trang bỏ qua, chỗ đang đọc hoặc dấu "đã xong", dù chưa đọc trang nào.
    pub progress: bool,
    /// Lời người học tự diễn đạt.
    pub attempts: u32,
    /// Lượt hỏi, giải nghĩa, tóm tắt.
    pub turns: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kinds {
    /// Highlight và đoạn còn vướng.
    pub marks: bool,
    pub progress: bool,
    /// Lượt hỏi AI và lời người học tự diễn đạt.
    pub ai: bool,
}

pub fn kept(conn: &Connection, doc: DocId) -> Result<Kept> {
    let kept = first(
        conn,
        "SELECT (SELECT count(*) FROM mark WHERE doc_id = d.id AND kind = 'highlight'),
                (SELECT count(*) FROM mark WHERE doc_id = d.id AND kind = 'stuck'),
                (SELECT count(*) FROM page_read WHERE doc_id = d.id AND is_read),
                d.finished_at IS NOT NULL
                  OR EXISTS (SELECT 1 FROM page_read WHERE doc_id = d.id)
                  OR EXISTS (SELECT 1 FROM doc_view WHERE doc_id = d.id),
                (SELECT count(*) FROM attempt WHERE doc_id = d.id),
                (SELECT count(*) FROM ai_turn WHERE doc_id = d.id)
         FROM doc d WHERE d.id = ?1",
        [doc.0],
        |r| {
            Ok(Kept {
                highlights: r.get(0)?,
                stuck: r.get(1)?,
                read_pages: r.get(2)?,
                progress: r.get(3)?,
                attempts: r.get(4)?,
                turns: r.get(5)?,
            })
        },
    )?;
    kept.ok_or(Error::NotFound("PDF"))
}

/// Xóa hẳn, được hết hoặc không gì cả.
pub fn clear(conn: &Connection, doc: DocId, what: Kinds) -> Result<()> {
    let run = |sql: &str| exec(conn, sql, [doc.0]);
    atomic(conn, || {
        if what.marks {
            run("DELETE FROM mark WHERE doc_id = ?1")?;
        }
        if what.progress {
            run("DELETE FROM page_read WHERE doc_id = ?1")?;
            run("DELETE FROM doc_view WHERE doc_id = ?1")?;
            run("UPDATE doc SET finished_at = NULL WHERE id = ?1")?;
        }
        if what.ai {
            run("DELETE FROM ai_turn WHERE doc_id = ?1")?;
            // Dòng của PDF khác còn trỏ sang thì chỉ bỏ liên kết
            run("UPDATE ai_turn SET attempt_id = NULL
                 WHERE attempt_id IN (SELECT id FROM attempt WHERE doc_id = ?1)")?;
            run("UPDATE attempt SET parent_id = NULL
                 WHERE parent_id IN (SELECT id FROM attempt WHERE doc_id = ?1)")?;
            run("DELETE FROM attempt WHERE doc_id = ?1")?;
        }
        Ok(())
    })
}
