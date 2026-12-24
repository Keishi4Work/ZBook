//! Highlight và đoạn "còn vướng".

use crate::error::{Error, Result};
use crate::meta::new_uuid;
use crate::page::text_enum;
use crate::progress::{ReadSource, mark_read};
use crate::util::{all, atomic, exec, first};
use rusqlite::{Connection, Row};
use zbook_core::anchor::Anchor;
use zbook_core::{DocId, PageIx, ProjectId};

text_enum!(MarkKind {
    Highlight = "highlight",
    Stuck = "stuck",
});

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub uuid: String,
    pub kind: MarkKind,
    pub doc: DocId,
    pub anchor: Anchor,
    /// Số thứ tự màu; `None` với "còn vướng".
    pub color: Option<u8>,
    /// Lúc người học bấm "hết vướng".
    pub resolved_at: Option<i64>,
    pub created_at: i64,
}

const COLS: &str = "m.uuid, m.kind, m.doc_id, m.anchor_json, m.color, m.resolved_at, m.created_at";

/// `anchor_json` không đọc được là dữ liệu hỏng, báo lỗi chứ không âm thầm bỏ highlight của người dùng.
fn row(r: &Row<'_>) -> rusqlite::Result<Mark> {
    let anchor = serde_json::from_str(r.get_ref(3)?.as_str()?).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(3, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(Mark {
        uuid: r.get(0)?,
        kind: MarkKind::from_db(r.get_ref(1)?.as_str()?)?,
        doc: DocId(r.get(2)?),
        anchor,
        color: r.get(4)?,
        resolved_at: r.get(5)?,
        created_at: r.get(6)?,
    })
}

/// Thêm một dấu. Trang có highlight cũng được tính là đã đọc (05 mục 4.6); "còn vướng" thì không.
pub fn add(
    conn: &Connection,
    kind: MarkKind,
    anchor: &Anchor,
    color: Option<u8>,
    now: i64,
) -> Result<Mark> {
    let doc = crate::doc::find_by_hash(conn, &anchor.doc)?.ok_or(Error::NotFound("PDF"))?;
    let mark = Mark {
        uuid: new_uuid(),
        kind,
        doc,
        anchor: anchor.clone(),
        color,
        resolved_at: None,
        created_at: now,
    };
    atomic(conn, || {
        insert(conn, &mark)?;
        if kind == MarkKind::Highlight {
            let pages = (anchor.start.page.0..=anchor.end.page.0).map(PageIx);
            mark_read(conn, doc, pages, ReadSource::Mark, now)?;
        }
        Ok(())
    })?;
    Ok(mark)
}

fn insert(conn: &Connection, m: &Mark) -> Result<()> {
    exec(
        conn,
        "INSERT INTO mark(uuid, kind, doc_id, page, anchor_json, color, resolved_at, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (
            &m.uuid,
            m.kind.as_str(),
            m.doc.0,
            m.anchor.start.page.0,
            serde_json::to_string(&m.anchor)?,
            m.color,
            m.resolved_at,
            m.created_at,
        ),
    )?;
    Ok(())
}

/// Xóa hẳn. Giữ `Mark` trả về để hoàn tác bằng [`restore`].
pub fn remove(conn: &Connection, uuid: &str) -> Result<Mark> {
    atomic(conn, || {
        let mark = first(
            conn,
            &format!("SELECT {COLS} FROM mark m WHERE m.uuid = ?1"),
            [uuid],
            row,
        )?
        .ok_or(Error::NotFound("highlight"))?;
        exec(conn, "DELETE FROM mark WHERE uuid = ?1", [uuid])?;
        Ok(mark)
    })
}

pub fn restore(conn: &Connection, mark: &Mark) -> Result<()> {
    insert(conn, mark)
}

pub fn set_color(conn: &Connection, uuid: &str, color: Option<u8>) -> Result<()> {
    changed(exec(
        conn,
        "UPDATE mark SET color = ?2 WHERE uuid = ?1",
        (uuid, color),
    )?)
}

/// "Hết vướng" (`Some(giờ)`) hoặc vướng lại (`None`).
pub fn set_resolved(conn: &Connection, uuid: &str, at: Option<i64>) -> Result<()> {
    changed(exec(
        conn,
        "UPDATE mark SET resolved_at = ?2 WHERE uuid = ?1",
        (uuid, at),
    )?)
}

/// Neo đã tìm lại được trên chữ mới sau khi OCR lại (07 mục 3.5).
pub fn set_anchor(conn: &Connection, uuid: &str, anchor: &Anchor) -> Result<()> {
    changed(exec(
        conn,
        "UPDATE mark SET anchor_json = ?2, page = ?3 WHERE uuid = ?1",
        (uuid, serde_json::to_string(anchor)?, anchor.start.page.0),
    )?)
}

fn changed(n: usize) -> Result<()> {
    if n == 0 {
        Err(Error::NotFound("highlight"))
    } else {
        Ok(())
    }
}

/// Mọi dấu của một PDF, theo trang.
pub fn list(conn: &Connection, doc: DocId) -> Result<Vec<Mark>> {
    all(
        conn,
        &format!("SELECT {COLS} FROM mark m WHERE m.doc_id = ?1 ORDER BY m.page, m.id"),
        [doc.0],
        row,
    )
}

/// Đoạn còn vướng chưa giải quyết trong project, theo thứ tự file rồi trang.
pub fn stuck_in_project(conn: &Connection, project: ProjectId) -> Result<Vec<Mark>> {
    all(
        conn,
        &format!(
            "SELECT {COLS} FROM project_doc pd JOIN mark m ON m.doc_id = pd.doc_id
             WHERE pd.project_id = ?1 AND pd.removed_at IS NULL
               AND m.kind = 'stuck' AND m.resolved_at IS NULL
             ORDER BY pd.sort_key, m.page, m.id"
        ),
        [project.0],
        row,
    )
}
