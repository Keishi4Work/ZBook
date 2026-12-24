//! Note: metadata trong `zbook.db`, chỉ mục trong `text.db`.
//!
//! Đường đọc ghi file `.md` (07 mục 8.2, 8.3) KHÔNG ở đây: module này chỉ nhận nội dung đã nằm trên đĩa.

use crate::error::{Error, Result};
use crate::index::{put_row, remove_row};
use crate::order::NOTES;
use crate::util::{all, atomic, exec, first, note_key};
use rusqlite::{Connection, Row};
use serde::{Deserialize, Serialize};
use zbook_core::anchor::{LinkTarget, TextPos, scan_note};
use zbook_core::{NoteId, PageIx, ProjectId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: NoteId,
    pub project: ProjectId,
    /// Đúng như trên đĩa, tính từ thư mục project.
    pub rel_path: String,
    pub title: String,
    /// Hash byte thô trên đĩa; `None` khi chưa từng ghi file.
    pub content_hash: Option<[u8; 32]>,
    pub removed_at: Option<i64>,
    pub sort_key: String,
}

const COLS: &str = "id, project_id, rel_path, title, content_hash, removed_at, sort_key";

fn row(r: &Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: NoteId(r.get(0)?),
        project: ProjectId(r.get(1)?),
        rel_path: r.get(2)?,
        title: r.get(3)?,
        content_hash: r.get(4)?,
        removed_at: r.get(5)?,
        sort_key: r.get(6)?,
    })
}

/// Tạo dòng note, chưa có file. Đường dẫn đang có note sống (không phân biệt hoa thường) thì báo lỗi.
///
/// Note đã xóa cùng tên không được hồi sinh: lần diễn đạt cũ thuộc về note cũ. Đúng là file cũ thì dùng [`revive`].
pub fn create(
    conn: &Connection,
    project: ProjectId,
    rel_path: &str,
    title: &str,
) -> Result<NoteId> {
    let key = valid_key(rel_path)?;
    atomic(conn, || {
        ensure_free(conn, project, &key, None)?;
        let sort = NOTES.key_at_end(conn, project.0)?;
        exec(
            conn,
            "INSERT INTO note(project_id, rel_path, path_key, title, sort_key) VALUES(?1, ?2, ?3, ?4, ?5)",
            (project.0, rel_path, key, title, sort),
        )?;
        Ok(NoteId(conn.last_insert_rowid()))
    })
}

fn valid_key(rel_path: &str) -> Result<String> {
    let key = note_key(rel_path);
    if key.trim().is_empty() {
        return Err(Error::Invalid("tên note trống".into()));
    }
    Ok(key)
}

fn ensure_free(
    conn: &Connection,
    project: ProjectId,
    key: &str,
    except: Option<NoteId>,
) -> Result<()> {
    let taken = first(
        conn,
        "SELECT id FROM note WHERE project_id = ?1 AND path_key = ?2 AND removed_at IS NULL",
        (project.0, key),
        |r| r.get(0).map(NoteId),
    )?;
    match taken {
        Some(id) if Some(id) != except => Err(Error::Invalid("tên note đã có".into())),
        _ => Ok(()),
    }
}

/// Đổi đường dẫn và tên sau khi file đã đổi tên trên đĩa.
pub fn rename(conn: &Connection, id: NoteId, rel_path: &str, title: &str) -> Result<()> {
    let key = valid_key(rel_path)?;
    atomic(conn, || {
        let note = get(conn, id)?.ok_or(Error::NotFound("note"))?;
        ensure_free(conn, note.project, &key, Some(id))?;
        exec(
            conn,
            "UPDATE note SET rel_path = ?2, path_key = ?3, title = ?4 WHERE id = ?1",
            (id.0, rel_path, key, title),
        )?;
        Ok(())
    })
}

/// Ghi nhận bản đang nằm trên đĩa. Chỉ gọi sau khi file đã ghi xong.
pub fn set_content_hash(conn: &Connection, id: NoteId, hash: [u8; 32]) -> Result<()> {
    changed(exec(
        conn,
        "UPDATE note SET content_hash = ?2 WHERE id = ?1",
        (id.0, hash),
    )?)
}

/// Gỡ mềm, để lần diễn đạt còn chỗ bám.
pub fn remove(conn: &Connection, id: NoteId, now: i64) -> Result<()> {
    atomic(conn, || {
        changed(exec(
            conn,
            "UPDATE note SET removed_at = ?2 WHERE id = ?1",
            (id.0, now),
        )?)?;
        exec(
            conn,
            "UPDATE project_doc SET companion_note_id = NULL WHERE companion_note_id = ?1",
            [id.0],
        )?;
        Ok(())
    })
}

/// Hoàn tác [`remove`] khi đúng file đó trở lại (lấy ra khỏi Thùng rác, cắm lại ổ): cùng tên và cùng nội dung.
pub fn revive(
    conn: &Connection,
    project: ProjectId,
    rel_path: &str,
    hash: [u8; 32],
) -> Result<Option<NoteId>> {
    first(
        conn,
        "UPDATE note SET removed_at = NULL WHERE id =
           (SELECT id FROM note WHERE project_id = ?1 AND rel_path = ?2 AND content_hash = ?3
              AND removed_at IS NOT NULL ORDER BY removed_at DESC LIMIT 1)
         RETURNING id",
        (project.0, rel_path, hash),
        |r| r.get(0).map(NoteId),
    )
}

/// Đặt thẳng khóa thứ tự mà giao diện đã tính từ hai hàng kề bên.
pub fn set_sort_key(conn: &Connection, id: NoteId, key: &str) -> Result<()> {
    changed(exec(
        conn,
        "UPDATE note SET sort_key = ?2 WHERE id = ?1",
        (id.0, key),
    )?)
}

/// Đặt ngay sau `after` trong nhóm Ghi chú (`None`: lên đầu).
pub fn place(conn: &Connection, id: NoteId, after: Option<NoteId>) -> Result<()> {
    let note = get(conn, id)?.ok_or(Error::NotFound("note"))?;
    NOTES.place(conn, note.project.0, id.0, after.map(|n| n.0))
}

fn changed(n: usize) -> Result<()> {
    if n == 0 {
        Err(Error::NotFound("note"))
    } else {
        Ok(())
    }
}

pub fn get(conn: &Connection, id: NoteId) -> Result<Option<Note>> {
    first(
        conn,
        &format!("SELECT {COLS} FROM note WHERE id = ?1"),
        [id.0],
        row,
    )
}

/// Note chưa xóa của project, theo thứ tự người dùng xếp.
pub fn list(conn: &Connection, project: ProjectId) -> Result<Vec<Note>> {
    all(
        conn,
        &format!(
            "SELECT {COLS} FROM note WHERE project_id = ?1 AND removed_at IS NULL ORDER BY sort_key, id"
        ),
        [project.0],
        row,
    )
}

/// Note sống ở đường dẫn này, không phân biệt hoa thường.
pub fn find(conn: &Connection, project: ProjectId, rel_path: &str) -> Result<Option<Note>> {
    first(
        conn,
        &format!(
            "SELECT {COLS} FROM note WHERE project_id = ?1 AND path_key = ?2 AND removed_at IS NULL"
        ),
        (project.0, note_key(rel_path)),
        row,
    )
}

// --- Chỉ mục trong text.db ---

/// Phần link cất ở `note_link.anchor_json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkAnchor {
    pub start: TextPos,
    pub end: TextPos,
    pub text_rev: u32,
    pub quote: String,
}

/// Một chỗ trong note trỏ tới PDF, để vẽ dấu ở lề.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backlink {
    pub note: NoteId,
    /// Dòng trong file, đếm từ 0.
    pub line: u32,
    pub anchor: LinkAnchor,
}

/// Đánh chỉ mục nội dung note đang nằm trên đĩa: chữ, FTS và link. Kết nối `db-text`.
pub fn index(
    conn: &Connection,
    id: NoteId,
    project: ProjectId,
    content_hash: [u8; 32],
    markdown: &str,
) -> Result<()> {
    let links = scan_note(markdown);
    atomic(conn, || {
        exec(
            conn,
            "INSERT INTO note_text(note_id, project_id, content_hash, text) VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(note_id) DO UPDATE SET project_id = excluded.project_id,
               content_hash = excluded.content_hash, text = excluded.text",
            (id.0, project.0, content_hash, markdown),
        )?;
        put_row(conn, "note_fts", id.0, markdown)?;
        exec(conn, "DELETE FROM note_link WHERE note_id = ?1", [id.0])?;
        for l in &links {
            let LinkTarget {
                doc_prefix,
                start,
                end,
                text_rev,
            } = l.target;
            let anchor = LinkAnchor {
                start,
                end,
                text_rev,
                quote: l.quote.clone(),
            };
            exec(
                conn,
                "INSERT INTO note_link(note_id, line, link_no, doc_prefix, page, anchor_json)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                (
                    id.0,
                    l.line,
                    l.link_no,
                    doc_prefix,
                    start.page.0,
                    serde_json::to_string(&anchor)?,
                ),
            )?;
        }
        Ok(())
    })
}

/// Hash của nội dung đang nằm trong chỉ mục. Kết nối đọc.
pub fn indexed(conn: &Connection, id: NoteId) -> Result<Option<[u8; 32]>> {
    first(
        conn,
        "SELECT content_hash FROM note_text WHERE note_id = ?1",
        [id.0],
        |r| r.get(0),
    )
}

/// Bỏ note khỏi chỉ mục. Kết nối `db-text`.
pub fn unindex(conn: &Connection, id: NoteId) -> Result<()> {
    atomic(conn, || {
        remove_row(conn, "note_fts", id.0)?;
        exec(conn, "DELETE FROM note_text WHERE note_id = ?1", [id.0])?;
        exec(conn, "DELETE FROM note_link WHERE note_id = ?1", [id.0])?;
        Ok(())
    })
}

/// Note có file nhưng chỉ mục thiếu hoặc cũ. Kết nối đọc.
pub fn to_index(conn: &Connection) -> Result<Vec<Note>> {
    all(
        conn,
        "SELECT n.id, n.project_id, n.rel_path, n.title, n.content_hash, n.removed_at, n.sort_key
         FROM u.note n JOIN u.project p ON p.id = n.project_id AND p.removed_at IS NULL
         LEFT JOIN note_text t ON t.note_id = n.id
         WHERE n.removed_at IS NULL AND n.content_hash IS NOT NULL
           AND (t.note_id IS NULL OR t.content_hash <> n.content_hash OR t.project_id <> n.project_id)
         ORDER BY n.id",
        [],
        row,
    )
}

/// Các trích dẫn trong mọi note trỏ về một trang của PDF. Kết nối đọc.
pub fn backlinks(conn: &Connection, doc_prefix: [u8; 8], page: PageIx) -> Result<Vec<Backlink>> {
    let rows = all(
        conn,
        "SELECT l.note_id, l.line, l.anchor_json FROM note_link l
         JOIN u.note n ON n.id = l.note_id AND n.removed_at IS NULL
         WHERE l.doc_prefix = ?1 AND l.page = ?2 ORDER BY l.note_id, l.line, l.link_no",
        (doc_prefix, page.0),
        |r| Ok((NoteId(r.get(0)?), r.get(1)?, r.get::<_, String>(2)?)),
    )?;
    rows.into_iter()
        .map(|(note, line, json)| {
            Ok(Backlink {
                note,
                line,
                anchor: serde_json::from_str(&json)?,
            })
        })
        .collect()
}
