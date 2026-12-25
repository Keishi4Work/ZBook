//! Đoạn người học đã diễn đạt hoặc còn vướng.

use crate::error::{Error, Result};
use crate::mark::{self, MarkKind};
use crate::meta::new_uuid;
use crate::util::{all, exec, first};
use rusqlite::Connection;
use rusqlite::types::Type;
use zbook_core::anchor::Anchor;
use zbook_core::{DocId, NoteId, ProjectId};

#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    /// `id` của dấu "còn vướng", hoặc số âm của `id` lần diễn đạt khi đoạn chưa từng bị đánh dấu.
    pub id: i64,
    pub doc: DocId,
    pub anchor: Anchor,
    /// Lời diễn đạt mới nhất.
    pub said: Option<String>,
    pub stuck: bool,
}

/// Một lần diễn đạt đã được Kiểm tra ý hiểu trả lời.
#[derive(Clone, Debug)]
pub struct Attempt {
    pub anchor: Anchor,
    pub said: String,
    /// Lần trước của cùng một chuỗi "Sửa và kiểm lại".
    pub parent: Option<i64>,
    /// Viết trong ghi chú nào. `None`: viết trong thẻ cạnh trang.
    pub note: Option<NoteId>,
    /// `None` khi người học tự so, không có kết luận.
    pub headline: Option<&'static str>,
    /// JSON nhận xét từng ý.
    pub result: Option<String>,
}

/// Ghi một lần diễn đạt, trả về `id` của nó. Ghi chú hoặc lần trước vừa bị xóa thì lời vẫn được giữ.
pub fn say(conn: &Connection, attempt: &Attempt, now: i64) -> Result<i64> {
    let a = &attempt.anchor;
    let doc = crate::doc::find_by_hash(conn, &a.doc)?.ok_or(Error::NotFound("PDF"))?;
    exec(
        conn,
        "INSERT INTO attempt(uuid, parent_id, doc_id, page, note_id, anchor_json, learner_text,
                             headline, result_json, created_at)
         VALUES(?1, (SELECT id FROM attempt WHERE id = ?2), ?3, ?4, (SELECT id FROM note WHERE id = ?5), ?6, ?7, ?8, ?9, ?10)",
        (
            new_uuid(),
            attempt.parent,
            doc.0,
            a.start.page.0,
            attempt.note.map(|n| n.0),
            serde_json::to_string(a)?,
            &attempt.said,
            attempt.headline,
            &attempt.result,
            now,
        ),
    )?;
    Ok(conn.last_insert_rowid())
}

/// Đánh dấu một đoạn là còn vướng, trả về [`Passage::id`]. Đoạn từng được gỡ dấu thì dấu cũ sáng lại.
pub fn mark_stuck(conn: &Connection, anchor: &Anchor, now: i64) -> Result<i64> {
    let doc = crate::doc::find_by_hash(conn, &anchor.doc)?.ok_or(Error::NotFound("PDF"))?;
    let uuid = match flag(conn, doc, anchor)? {
        Some(old) => {
            mark::set_resolved(conn, &old, None)?;
            old
        }
        None => mark::add(conn, MarkKind::Stuck, anchor, None, now)?.uuid,
    };
    let id = first(conn, "SELECT id FROM mark WHERE uuid = ?1", [uuid], |r| {
        r.get(0)
    })?;
    id.ok_or(Error::NotFound("đoạn"))
}

/// Dấu "còn vướng" của đúng đoạn này, kể cả đã gỡ.
fn flag(conn: &Connection, doc: DocId, anchor: &Anchor) -> Result<Option<String>> {
    let marks = mark::list(conn, doc)?;
    let old = (marks.into_iter())
        .rfind(|m| m.kind == MarkKind::Stuck && place(&m.anchor) == place(anchor));
    Ok(old.map(|m| m.uuid))
}

/// Các đoạn còn vướng của một PDF, kèm [`Passage::id`].
pub fn stuck_in_doc(conn: &Connection, doc: DocId) -> Result<Vec<(i64, Anchor)>> {
    all(
        conn,
        "SELECT id, anchor_json FROM mark
         WHERE doc_id = ?1 AND kind = 'stuck' AND resolved_at IS NULL ORDER BY page, id",
        [doc.0],
        |r| Ok((r.get(0)?, anchor(r.get_ref(1)?.as_str()?)?)),
    )
}

/// Các đoạn của project, theo thứ tự file rồi vị trí. Cùng một đoạn thì gộp lần diễn đạt với dấu vướng.
pub fn in_project(conn: &Connection, project: ProjectId) -> Result<Vec<Passage>> {
    let mut out: Vec<Passage> = Vec::new();
    // Mới nhất trước, nên lần sau của cùng đoạn là lời cũ
    for said in said(
        conn,
        "pd.project_id = ?1 AND pd.removed_at IS NULL",
        project.0,
    )? {
        if !out.iter().any(|p| same(p, &said)) {
            out.push(said);
        }
    }
    let marks = all(
        conn,
        "SELECT m.id, m.doc_id, m.anchor_json, m.resolved_at IS NULL
         FROM project_doc pd JOIN mark m ON m.doc_id = pd.doc_id
         WHERE pd.project_id = ?1 AND pd.removed_at IS NULL AND m.kind = 'stuck' ORDER BY m.id",
        [project.0],
        |r| {
            Ok(Passage {
                id: r.get(0)?,
                doc: DocId(r.get(1)?),
                anchor: anchor(r.get_ref(2)?.as_str()?)?,
                said: None,
                stuck: r.get(3)?,
            })
        },
    )?;
    for m in marks {
        match out.iter_mut().find(|p| same(p, &m)) {
            Some(p) if !p.stuck => (p.id, p.stuck) = (m.id, m.stuck),
            Some(_) => {}
            None if m.stuck => out.push(m),
            None => {}
        }
    }
    let docs = all(
        conn,
        "SELECT doc_id FROM project_doc WHERE project_id = ?1 ORDER BY sort_key, doc_id",
        [project.0],
        |r| r.get(0).map(DocId),
    )?;
    out.sort_by_key(|p| (docs.iter().position(|d| *d == p.doc), p.anchor.start));
    Ok(out)
}

/// Số đoạn đã diễn đạt của project.
pub fn expressed(conn: &Connection, project: ProjectId) -> Result<u32> {
    let all = in_project(conn, project)?;
    Ok(all.iter().filter(|p| p.said.is_some()).count() as u32)
}

/// Đặt hoặc gỡ "còn vướng" theo `id` của [`Passage`].
pub fn set_stuck(conn: &Connection, id: i64, stuck: bool, now: i64) -> Result<()> {
    let mark = if id > 0 {
        first(conn, "SELECT uuid FROM mark WHERE id = ?1", [id], |r| {
            r.get::<_, String>(0)
        })?
    } else {
        let found = said(conn, "a.id = -?1", id)?;
        let said = found.first().ok_or(Error::NotFound("đoạn"))?;
        if stuck {
            return mark_stuck(conn, &said.anchor, now).map(drop);
        }
        let Some(old) = flag(conn, said.doc, &said.anchor)? else {
            return Ok(());
        };
        Some(old)
    };
    let uuid = mark.ok_or(Error::NotFound("đoạn"))?;
    mark::set_resolved(conn, &uuid, (!stuck).then_some(now))
}

/// Lần diễn đạt cuối của mỗi chuỗi "Sửa và kiểm lại", mới nhất trước.
fn said(conn: &Connection, filter: &str, value: i64) -> Result<Vec<Passage>> {
    all(
        conn,
        &format!(
            "SELECT DISTINCT a.id, a.doc_id, a.anchor_json, a.learner_text
             FROM attempt a JOIN project_doc pd ON pd.doc_id = a.doc_id
             WHERE {filter} AND NOT EXISTS (SELECT 1 FROM attempt b WHERE b.parent_id = a.id)
             ORDER BY a.id DESC"
        ),
        [value],
        |r| {
            Ok(Passage {
                id: -r.get::<_, i64>(0)?,
                doc: DocId(r.get(1)?),
                anchor: anchor(r.get_ref(2)?.as_str()?)?,
                said: Some(r.get(3)?),
                stuck: false,
            })
        },
    )
}

/// Cả chữ nữa: trang được nhận dạng lại thì cùng vị trí ký tự có khi đã là đoạn khác.
fn place(a: &Anchor) -> impl PartialEq + '_ {
    (a.start, a.end, &*a.quote)
}

fn same(a: &Passage, b: &Passage) -> bool {
    a.doc == b.doc && place(&a.anchor) == place(&b.anchor)
}

/// Như [`mark::list`]: neo không đọc được là dữ liệu hỏng, báo lỗi chứ không âm thầm bỏ.
fn anchor(json: &str) -> rusqlite::Result<Anchor> {
    serde_json::from_str(json)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(2, Type::Text, Box::new(e)))
}
