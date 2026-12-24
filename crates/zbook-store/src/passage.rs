//! Đoạn người học đã diễn đạt hoặc còn vướng, cho tab Tiến độ.

use crate::error::{Error, Result};
use crate::mark::{self, MarkKind};
use crate::util::{all, first};
use rusqlite::Connection;
use rusqlite::types::Type;
use zbook_core::anchor::Anchor;
use zbook_core::{DocId, ProjectId};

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

/// Đặt hoặc gỡ "còn vướng" theo `id` của [`Passage`].
pub fn set_stuck(conn: &Connection, id: i64, stuck: bool, now: i64) -> Result<()> {
    let mark = if id > 0 {
        first(conn, "SELECT uuid FROM mark WHERE id = ?1", [id], |r| {
            r.get::<_, String>(0)
        })?
    } else {
        let found = said(conn, "a.id = -?1", id)?;
        let said = found.first().ok_or(Error::NotFound("đoạn"))?;
        let marks = mark::list(conn, said.doc)?;
        let old = (marks.into_iter())
            .rfind(|m| m.kind == MarkKind::Stuck && range(&m.anchor) == range(&said.anchor));
        if old.is_none() && stuck {
            mark::add(conn, MarkKind::Stuck, &said.anchor, None, now)?;
            return Ok(());
        }
        if old.is_none() {
            return Ok(());
        }
        old.map(|m| m.uuid)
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

fn range(a: &Anchor) -> impl PartialEq + use<> {
    (a.start, a.end)
}

fn same(a: &Passage, b: &Passage) -> bool {
    a.doc == b.doc && range(&a.anchor) == range(&b.anchor)
}

/// Như [`mark::list`]: neo không đọc được là dữ liệu hỏng, báo lỗi chứ không âm thầm bỏ.
fn anchor(json: &str) -> rusqlite::Result<Anchor> {
    serde_json::from_str(json)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(2, Type::Text, Box::new(e)))
}
