//! Giữ hai DB khớp nhau, chạy mỗi lần mở app (07 mục 3.6).

use crate::error::{Error, Result};
use crate::index::{put_row, remove_row};
use crate::meta::{STORE_UUID, new_uuid};
use crate::page::{drop_doc, remove_fts_of};
use crate::util::{all, atomic, exec, first};
use rusqlite::Connection;
use std::collections::HashMap;
use zbook_core::tuning::PAGES_PER_DOC;
use zbook_core::{DocId, NoteId};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Hai kho không cùng `store_uuid`: `zbook.db` vừa được khôi phục hoặc `text.db` vừa tạo lại.
    pub store_changed: bool,
    /// Chữ đã chuyển sang `doc_id` mới của cùng một hash.
    pub moved: Vec<(DocId, DocId)>,
    /// Hash lạ, đã xóa khỏi `text.db`.
    pub dropped: usize,
    /// PDF thiếu `doc_ref` hoặc thiếu trang; [`crate::page::docs_to_open`] sẽ trả về chúng.
    pub incomplete: Vec<DocId>,
    /// Note có chỉ mục cũ, đã xóa; [`crate::note::to_index`] sẽ trả về chúng.
    pub stale_notes: usize,
}

/// `user` là `zbook.db`, `text` là `text.db`, đều là kết nối ghi. Chỉ ghi vào `text.db`, trong một giao dịch, trừ
/// `store_uuid` lần đầu của `zbook.db`.
pub fn reconcile(user: &Connection, text: &Connection) -> Result<Reconciled> {
    let uuid = match store_uuid(user)? {
        Some(u) => u,
        None => reset_store_uuid(user)?,
    };
    atomic(text, || {
        let mut out = Reconciled {
            store_changed: store_uuid(text)?.is_some_and(|t| t != uuid),
            ..Default::default()
        };
        docs(user, text, &mut out)?;
        notes(user, text, &mut out)?;
        set_store_uuid(text, &uuid)?;
        Ok(out)
    })
}

fn store_uuid(conn: &Connection) -> Result<Option<String>> {
    first(
        conn,
        "SELECT value FROM main.meta WHERE key = ?1",
        [STORE_UUID],
        |r| r.get(0),
    )
}

fn set_store_uuid(conn: &Connection, uuid: &str) -> Result<()> {
    crate::meta::set(conn, STORE_UUID, Some(uuid))
}

/// Bước 4: sau khi khôi phục từ sao lưu, đổi `store_uuid` của `zbook.db`.
pub(crate) fn reset_store_uuid(user: &Connection) -> Result<String> {
    let uuid = new_uuid();
    set_store_uuid(user, &uuid)?;
    Ok(uuid)
}

/// Bước 1 và 2.
fn docs(user: &Connection, text: &Connection, out: &mut Reconciled) -> Result<()> {
    let hash_row = |r: &rusqlite::Row<'_>| Ok((r.get::<_, i64>(0)?, r.get::<_, [u8; 32]>(1)?));
    let docs: Vec<(i64, [u8; 32], Option<i64>)> =
        all(user, "SELECT id, hash, page_count FROM doc", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
    let by_hash: HashMap<[u8; 32], i64> = docs.iter().map(|(id, h, _)| (*h, *id)).collect();
    let refs = all(text, "SELECT doc_id, hash FROM doc_ref", [], hash_row)?;

    let mut moves = Vec::new();
    for (old, hash) in &refs {
        match by_hash.get(hash) {
            Some(new) if new == old => {}
            Some(new) => moves.push((*old, *new)),
            None => {
                drop_doc(text, DocId(*old))?;
                out.dropped += 1;
            }
        }
    }
    // Trang không có `doc_ref` thì không biết là của cuốn nào.
    for orphan in all(
        text,
        "SELECT DISTINCT doc_id FROM page WHERE doc_id NOT IN (SELECT doc_id FROM doc_ref)",
        [],
        |r| r.get(0).map(DocId),
    )? {
        drop_doc(text, orphan)?;
        out.dropped += 1;
    }
    move_docs(text, &moves)?;
    out.moved = moves
        .into_iter()
        .map(|(a, b)| (DocId(a), DocId(b)))
        .collect();

    let have: HashMap<i64, i64> = all(
        text,
        "SELECT f.doc_id, (SELECT count(*) FROM page p WHERE p.doc_id = f.doc_id) FROM doc_ref f",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?
    .into_iter()
    .collect();
    out.incomplete = docs
        .iter()
        .filter(|(id, _, count)| match (have.get(id), count) {
            (Some(n), Some(count)) => n != count,
            // Chưa mở được lần nào thì chưa có gì để thiếu.
            (_, None) => false,
            (None, Some(_)) => true,
        })
        .map(|(id, _, _)| DocId(*id))
        .collect();
    Ok(())
}

/// Đổi `doc_id` hàng loạt. Đi qua số âm vì hai cuốn có thể đổi chỗ cho nhau. FTS không đổi được `rowid`
/// nên xóa rồi chèn lại từ `page.text`.
fn move_docs(text: &Connection, moves: &[(i64, i64)]) -> Result<()> {
    if moves.iter().any(|(_, new)| *new <= 0) {
        return Err(Error::Corrupt("doc_id không dương".into()));
    }
    for (old, new) in moves {
        remove_fts_of(text, DocId(*old))?;
        exec(
            text,
            "UPDATE page SET doc_id = -?2, page_id = -(?2 * ?3 + page) WHERE doc_id = ?1",
            (old, new, PAGES_PER_DOC),
        )?;
        exec(
            text,
            "UPDATE doc_ref SET doc_id = -?2 WHERE doc_id = ?1",
            (old, new),
        )?;
    }
    for (_, new) in moves {
        exec(
            text,
            "UPDATE page SET doc_id = ?1, page_id = -page_id WHERE doc_id = -?1",
            [new],
        )?;
        exec(
            text,
            "UPDATE doc_ref SET doc_id = ?1 WHERE doc_id = -?1",
            [new],
        )?;
        let mut stmt = text.prepare_cached(
            "SELECT page_id, text FROM page WHERE doc_id = ?1 AND text IS NOT NULL",
        )?;
        let mut rows = stmt.query([new])?;
        while let Some(r) = rows.next()? {
            let body: String = r.get(1)?;
            put_row(text, "page_fts", r.get(0)?, &body)?;
        }
    }
    Ok(())
}

/// Bước 3. Nội dung mới do `io-notes` đọc từ file `.md`, nên ở đây chỉ xóa phần lệch.
fn notes(user: &Connection, text: &Connection, out: &mut Reconciled) -> Result<()> {
    type Indexed = (i64, Option<[u8; 32]>);
    let live: HashMap<i64, Indexed> = all(
        user,
        "SELECT id, project_id, content_hash FROM note WHERE removed_at IS NULL",
        [],
        |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))),
    )?
    .into_iter()
    .collect();
    let indexed: Vec<(i64, Indexed)> = all(
        text,
        "SELECT note_id, project_id, content_hash FROM note_text",
        [],
        |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))),
    )?;
    for (id, have) in indexed {
        if live.get(&id) != Some(&have) {
            crate::note::unindex(text, NoteId(id))?;
            out.stale_notes += 1;
        }
    }
    // Link còn sót của note không có `note_text`.
    for id in all(
        text,
        "SELECT DISTINCT note_id FROM note_link WHERE note_id NOT IN (SELECT note_id FROM note_text)",
        [],
        |r| r.get::<_, i64>(0),
    )? {
        remove_row(text, "note_fts", id)?;
        exec(text, "DELETE FROM note_link WHERE note_id = ?1", [id])?;
    }
    Ok(())
}
