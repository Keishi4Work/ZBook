//! PDF: danh tính theo hash, các đường dẫn đã thấy, và chỗ của nó trong từng project.

use crate::error::{Error, Result};
use crate::order::{self, DOCS};
use crate::page::text_enum;
use crate::util::{all, atomic, clean_path, exec, first, path_key};
use rusqlite::{Connection, OptionalExtension, Row};
use std::path::{Path, PathBuf};
use zbook_core::tuning::PAGE_MAX_CRASHES;
use zbook_core::{DocHash, DocId, FolderId, NoteId, PageIx, ProjectId};

text_enum!(
    /// `doc.state`.
    DocState {
        Checking = "checking",
        Ok = "ok",
        /// Cần mật khẩu.
        Locked = "locked",
        Broken = "broken",
    }
);

text_enum!(
    /// Màu giấy khi đọc.
    PageTheme {
        Original = "original",
        Soft = "soft",
        Dark = "dark",
    }
);

/// File vừa băm xong.
#[derive(Clone, Debug)]
pub struct NewDoc {
    pub hash: DocHash,
    pub title: String,
    pub path: PathBuf,
    pub size: u64,
    /// Mili giây Unix.
    pub mtime: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Added {
    /// Nội dung chưa từng thấy: phải trích chữ.
    New,
    /// Nội dung đã có ở project khác: dùng lại chữ, tiến độ và highlight.
    Known,
    /// Từng ở project này rồi bị gỡ: về đúng chỗ cũ.
    Restored,
    /// "Đã có trong project".
    AlreadyInProject,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    pub id: DocId,
    pub hash: DocHash,
    pub title: String,
    pub page_count: Option<u32>,
    pub size: u64,
    pub state: DocState,
    pub broken_reason: Option<String>,
    pub page_theme: PageTheme,
    pub finished_at: Option<i64>,
    pub added_at: i64,
}

/// Một dòng trong nhóm PDF của project.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectDoc {
    pub doc: Doc,
    pub companion_note: Option<NoteId>,
    /// Đường dẫn thấy gần đây nhất.
    pub path: Option<PathBuf>,
    pub sort_key: String,
    /// `None`: chưa xếp vào thư mục nào.
    pub folder: Option<FolderId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocPath {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: i64,
    pub seen_at: i64,
}

const COLS: &str =
    "d.id, d.hash, d.title, d.page_count, d.size, d.state, d.broken_reason, d.page_theme,
     d.finished_at, d.added_at";

fn row(r: &Row<'_>) -> rusqlite::Result<Doc> {
    Ok(Doc {
        id: DocId(r.get(0)?),
        hash: DocHash(r.get(1)?),
        title: r.get(2)?,
        page_count: r.get(3)?,
        size: r.get::<_, i64>(4)? as u64,
        state: DocState::from_db(r.get_ref(5)?.as_str()?)?,
        broken_reason: r.get(6)?,
        page_theme: PageTheme::from_db(r.get_ref(7)?.as_str()?)?,
        finished_at: r.get(8)?,
        added_at: r.get(9)?,
    })
}

/// Thêm một file vào project. Danh tính là hash, nên cùng nội dung ở hai chỗ vẫn là một PDF.
pub fn add(
    conn: &Connection,
    project: ProjectId,
    new: &NewDoc,
    now: i64,
) -> Result<(DocId, Added)> {
    atomic(conn, || {
        let known = find_by_hash(conn, &new.hash)?;
        let id = match known {
            Some(id) => id,
            None => insert(conn, &new.hash, &new.title, new.size, now)?,
        };
        add_path(conn, id, &new.path, new.size, new.mtime, now)?;
        let link = first(
            conn,
            "SELECT removed_at IS NOT NULL FROM project_doc WHERE project_id = ?1 AND doc_id = ?2",
            (project.0, id.0),
            |r| r.get::<_, bool>(0),
        )?;
        let added = match link {
            Some(false) => Added::AlreadyInProject,
            Some(true) => {
                restore(conn, project, id)?;
                Added::Restored
            }
            None => {
                let key = order::end_of_tree(conn, project)?;
                exec(
                    conn,
                    "INSERT INTO project_doc(project_id, doc_id, sort_key) VALUES(?1, ?2, ?3)",
                    (project.0, id.0, key),
                )?;
                if known.is_some() {
                    Added::Known
                } else {
                    Added::New
                }
            }
        };
        Ok((id, added))
    })
}

pub(crate) fn insert(
    conn: &Connection,
    hash: &DocHash,
    title: &str,
    size: u64,
    now: i64,
) -> Result<DocId> {
    exec(
        conn,
        "INSERT INTO doc(hash, title, size, added_at) VALUES(?1, ?2, ?3, ?4)",
        (hash.0, title, size as i64, now),
    )?;
    let id = DocId(conn.last_insert_rowid());
    // Bản cũ của một PDF khác giờ là PDF riêng: link mang hash này về đúng nó
    exec(conn, "DELETE FROM doc_alias WHERE hash = ?1", [hash.0])?;
    Ok(id)
}

/// Người dùng nhận nội dung mới ở `path` làm bản của `doc`. Tiến độ theo số trang, chỗ đã đánh dấu, lần diễn đạt
/// và note kèm còn nguyên; hash cũ được nhớ để link trong ghi chú vẫn tìm ra.
///
/// Trả về PDF giữ nội dung ấy: thường là chính `doc`. Nội dung mới đã là một PDF khác thì `doc` nhập vào PDF đó.
pub fn replace(
    conn: &Connection,
    doc: DocId,
    hash: &DocHash,
    path: &Path,
    size: u64,
    mtime: i64,
    now: i64,
) -> Result<DocId> {
    atomic(conn, || {
        let old = get(conn, doc)?.ok_or(Error::NotFound("PDF"))?;
        let id = match find_by_hash(conn, hash)? {
            Some(same) if same == doc => doc,
            Some(other) => {
                merge(conn, &old, other, hash)?;
                other
            }
            None => {
                exec(
                    conn,
                    "UPDATE doc SET hash = ?2, size = ?3, page_count = NULL, state = 'checking',
                       broken_reason = NULL, crash_pages = '[]' WHERE id = ?1",
                    (doc.0, hash.0, size as i64),
                )?;
                exec(conn, "DELETE FROM doc_path WHERE doc_id = ?1", [doc.0])?;
                exec(conn, "DELETE FROM doc_alias WHERE hash = ?1", [hash.0])?;
                adopt(conn, doc, doc, &old.hash, hash)?;
                doc
            }
        };
        add_path(conn, id, path, size, mtime, now)?;
        Ok(id)
    })
}

/// Thứ bám vào nội dung `old_hash` của `from` chuyển sang `to`, giờ mang `hash`.
fn adopt(
    conn: &Connection,
    from: DocId,
    to: DocId,
    old_hash: &DocHash,
    hash: &DocHash,
) -> Result<()> {
    for table in ["mark", "attempt", "ai_turn"] {
        exec(
            conn,
            &format!(
                "UPDATE {table} SET doc_id = ?2, anchor_json = CASE WHEN json_valid(anchor_json)
                   THEN json_set(anchor_json, '$.doc', ?3) ELSE anchor_json END WHERE doc_id = ?1"
            ),
            (from.0, to.0, hash.to_hex()),
        )?;
    }
    exec(
        conn,
        "UPDATE doc_alias SET doc_id = ?2 WHERE doc_id = ?1",
        (from.0, to.0),
    )?;
    exec(
        conn,
        "INSERT INTO doc_alias(hash, doc_id) VALUES(?1, ?2)",
        (old_hash.0, to.0),
    )?;
    Ok(())
}

/// Nhập `old` vào `to`: đứng vào chỗ của nó trong từng project, thêm những gì `to` chưa có, rồi bỏ dòng `old`.
fn merge(conn: &Connection, old: &Doc, to: DocId, hash: &DocHash) -> Result<()> {
    let ids = (old.id.0, to.0);
    // Không dùng ON CONFLICT ở bảng này: nó đè lên `OR IGNORE` trong trigger của `project_file::track_changes`
    exec(
        conn,
        "UPDATE project_doc AS l SET
           companion_note_id = COALESCE(l.companion_note_id, o.companion_note_id),
           sort_key = iif(l.removed_at IS NULL OR o.removed_at IS NOT NULL, l.sort_key, o.sort_key),
           folder_id = iif(l.removed_at IS NULL OR o.removed_at IS NOT NULL, l.folder_id, o.folder_id),
           removed_at = iif(o.removed_at IS NULL, NULL, l.removed_at)
         FROM project_doc o WHERE o.doc_id = ?1 AND l.doc_id = ?2 AND l.project_id = o.project_id",
        ids,
    )?;
    exec(
        conn,
        "INSERT INTO project_doc(project_id, doc_id, sort_key, folder_id, companion_note_id, removed_at)
         SELECT project_id, ?2, sort_key, folder_id, companion_note_id, removed_at FROM project_doc o
         WHERE doc_id = ?1
           AND NOT EXISTS(SELECT 1 FROM project_doc l WHERE l.doc_id = ?2 AND l.project_id = o.project_id)",
        ids,
    )?;
    exec(
        conn,
        "INSERT INTO page_read(doc_id, page, dwell_ms, is_read, source, skipped, updated_at)
         SELECT ?2, page, dwell_ms, is_read, source, skipped, updated_at FROM page_read WHERE doc_id = ?1
         ON CONFLICT(doc_id, page) DO UPDATE SET dwell_ms = excluded.dwell_ms, is_read = excluded.is_read,
           source = excluded.source, skipped = excluded.skipped, updated_at = excluded.updated_at
         WHERE is_read = 0 AND skipped = 0",
        ids,
    )?;
    exec(
        conn,
        "INSERT INTO doc_view(doc_id, page, y_frac, zoom, fit, updated_at)
         SELECT ?2, page, y_frac, zoom, fit, updated_at FROM doc_view WHERE doc_id = ?1
         ON CONFLICT(doc_id) DO NOTHING",
        ids,
    )?;
    exec(
        conn,
        "UPDATE doc SET finished_at = COALESCE(finished_at, ?2) WHERE id = ?1",
        (to.0, old.finished_at),
    )?;
    for table in ["project_doc", "page_read", "doc_view", "doc_path"] {
        exec(
            conn,
            &format!("DELETE FROM {table} WHERE doc_id = ?1"),
            [old.id.0],
        )?;
    }
    adopt(conn, old.id, to, &old.hash, hash)?;
    exec(conn, "DELETE FROM doc WHERE id = ?1", [old.id.0])?;
    Ok(())
}

/// Hash cũ của PDF, những bản đã thay bằng [`replace`].
pub fn old_hashes(conn: &Connection, doc: DocId) -> Result<Vec<DocHash>> {
    all(
        conn,
        "SELECT hash FROM doc_alias WHERE doc_id = ?1 ORDER BY hash",
        [doc.0],
        |r| r.get(0).map(DocHash),
    )
}

/// Gỡ khỏi project, có thể hoàn tác. File gốc, chữ đã trích và tiến độ còn nguyên.
pub fn remove(conn: &Connection, project: ProjectId, doc: DocId, now: i64) -> Result<()> {
    update_link(conn, project, doc, "removed_at = ?3", Some(now))
}

/// Hoàn tác [`remove`]: về đúng vị trí cũ trong danh sách.
pub fn restore(conn: &Connection, project: ProjectId, doc: DocId) -> Result<()> {
    update_link(conn, project, doc, "removed_at = ?3", None::<i64>)
}

/// Đặt ngay sau `after` trong nhóm PDF (`None`: lên đầu).
pub fn place(
    conn: &Connection,
    project: ProjectId,
    doc: DocId,
    after: Option<DocId>,
) -> Result<()> {
    DOCS.place(conn, project.0, doc.0, after.map(|d| d.0))
}

/// Đặt thẳng khóa thứ tự mà giao diện đã tính từ hai hàng kề bên.
pub fn set_sort_key(conn: &Connection, project: ProjectId, doc: DocId, key: &str) -> Result<()> {
    update_link(conn, project, doc, "sort_key = ?3", key)
}

/// Các project đang có PDF này.
pub fn projects_of(conn: &Connection, doc: DocId) -> Result<Vec<ProjectId>> {
    all(
        conn,
        "SELECT pd.project_id FROM project_doc pd JOIN project p ON p.id = pd.project_id
         WHERE pd.doc_id = ?1 AND pd.removed_at IS NULL AND p.removed_at IS NULL",
        [doc.0],
        |r| r.get(0).map(ProjectId),
    )
}

/// Note kèm: nơi trích dẫn rơi vào khi chưa mở note nào.
pub fn set_companion(
    conn: &Connection,
    project: ProjectId,
    doc: DocId,
    note: Option<NoteId>,
) -> Result<()> {
    update_link(
        conn,
        project,
        doc,
        "companion_note_id = ?3",
        note.map(|n| n.0),
    )
}

fn update_link(
    conn: &Connection,
    project: ProjectId,
    doc: DocId,
    set: &str,
    v: impl rusqlite::ToSql,
) -> Result<()> {
    let n = exec(
        conn,
        &format!("UPDATE project_doc SET {set} WHERE project_id = ?1 AND doc_id = ?2"),
        (project.0, doc.0, v),
    )?;
    if n == 0 {
        return Err(Error::NotFound("PDF trong project"));
    }
    Ok(())
}

pub fn get(conn: &Connection, id: DocId) -> Result<Option<Doc>> {
    first(
        conn,
        &format!("SELECT {COLS} FROM doc d WHERE d.id = ?1"),
        [id.0],
        row,
    )
}

pub fn find_by_hash(conn: &Connection, hash: &DocHash) -> Result<Option<DocId>> {
    first(conn, "SELECT id FROM doc WHERE hash = ?1", [hash.0], |r| {
        r.get(0).map(DocId)
    })
}

/// Tìm PDF từ link `zbook://` trong note, vốn chỉ mang 8 byte đầu của hash. Link cũ hơn lần đổi bản cũng tìm ra.
pub fn find_by_prefix(conn: &Connection, prefix: [u8; 8]) -> Result<Option<DocId>> {
    let mut upper = [0xff; 32];
    upper[..8].copy_from_slice(&prefix);
    let find = |sql| first(conn, sql, (prefix, upper), |r| r.get(0).map(DocId));
    match find("SELECT id FROM doc WHERE hash BETWEEN ?1 AND ?2 ORDER BY hash LIMIT 1")? {
        Some(id) => Ok(Some(id)),
        None => {
            find("SELECT doc_id FROM doc_alias WHERE hash BETWEEN ?1 AND ?2 ORDER BY hash LIMIT 1")
        }
    }
}

/// PDF đang ở `path`, theo lần thấy gần nhất.
pub fn find_by_path(conn: &Connection, path: &Path) -> Result<Option<DocId>> {
    let exact = first(
        conn,
        "SELECT doc_id FROM doc_path WHERE path = ?1 ORDER BY seen_at DESC LIMIT 1",
        [clean_path(path)],
        |r| r.get(0).map(DocId),
    )?;
    if exact.is_some() {
        return Ok(exact);
    }
    // Cùng file nhưng gõ khác hoa thường: chỉ mục của SQLite không gập hoa thường Unicode nên so trong Rust.
    let key = path_key(&path.to_string_lossy());
    Ok(all(
        conn,
        "SELECT path, doc_id FROM doc_path ORDER BY seen_at DESC",
        [],
        |r| Ok((r.get::<_, String>(0)?, DocId(r.get(1)?))),
    )?
    .into_iter()
    .find(|(p, _)| path_key(p) == key)
    .map(|(_, id)| id))
}

/// PDF của project theo thứ tự người dùng xếp.
pub fn list(conn: &Connection, project: ProjectId) -> Result<Vec<ProjectDoc>> {
    all(
        conn,
        &format!(
            "SELECT {COLS},
               (SELECT n.id FROM note n WHERE n.id = pd.companion_note_id AND n.removed_at IS NULL),
               (SELECT path FROM doc_path dp WHERE dp.doc_id = d.id ORDER BY seen_at DESC, path LIMIT 1),
               pd.sort_key, pd.folder_id
             FROM project_doc pd JOIN doc d ON d.id = pd.doc_id
             WHERE pd.project_id = ?1 AND pd.removed_at IS NULL ORDER BY pd.sort_key, d.id"
        ),
        [project.0],
        |r| {
            Ok(ProjectDoc {
                doc: row(r)?,
                companion_note: r.get::<_, Option<i64>>(10)?.map(NoteId),
                path: r.get::<_, Option<String>>(11)?.map(PathBuf::from),
                sort_key: r.get(12)?,
                folder: r.get::<_, Option<i64>>(13)?.map(FolderId),
            })
        },
    )
}

/// Mọi nơi đã thấy nội dung này, gần đây nhất trước.
pub fn paths(conn: &Connection, doc: DocId) -> Result<Vec<DocPath>> {
    all(
        conn,
        "SELECT path, size, mtime, seen_at FROM doc_path WHERE doc_id = ?1 ORDER BY seen_at DESC, path",
        [doc.0],
        |r| {
            Ok(DocPath {
                path: PathBuf::from(r.get::<_, String>(0)?),
                size: r.get::<_, i64>(1)? as u64,
                mtime: r.get(2)?,
                seen_at: r.get(3)?,
            })
        },
    )
}

/// Ghi nhận PDF ở `path`. Cùng file viết khác hoa thường thì thay dòng cũ.
pub fn add_path(
    conn: &Connection,
    doc: DocId,
    path: &Path,
    size: u64,
    mtime: i64,
    now: i64,
) -> Result<()> {
    atomic(conn, || {
        remove_path(conn, doc, path)?;
        exec(
            conn,
            "INSERT INTO doc_path(doc_id, path, size, mtime, seen_at) VALUES(?1, ?2, ?3, ?4, ?5)",
            (doc.0, clean_path(path), size as i64, mtime, now),
        )?;
        Ok(())
    })
}

pub fn remove_path(conn: &Connection, doc: DocId, path: &Path) -> Result<()> {
    let key = path_key(&path.to_string_lossy());
    for p in paths(conn, doc)? {
        let old = p.path.to_string_lossy();
        if path_key(&old) == key {
            exec(
                conn,
                "DELETE FROM doc_path WHERE doc_id = ?1 AND path = ?2",
                (doc.0, old.as_ref()),
            )?;
        }
    }
    Ok(())
}

/// Worker đã mở được file.
pub fn set_opened(conn: &Connection, doc: DocId, page_count: u32) -> Result<()> {
    update(
        conn,
        doc,
        "state = 'ok', broken_reason = NULL, page_count = ?2",
        page_count,
    )
}

/// `Broken` kèm lý do; đặt lại `Checking` để thử mở lại ("Thử lại", vừa nhập mật khẩu).
pub fn set_state(
    conn: &Connection,
    doc: DocId,
    state: DocState,
    reason: Option<&str>,
) -> Result<()> {
    let n = exec(
        conn,
        "UPDATE doc SET state = ?2, broken_reason = ?3 WHERE id = ?1",
        (doc.0, state.as_str(), reason),
    )?;
    if n == 0 {
        return Err(Error::NotFound("PDF"));
    }
    Ok(())
}

pub fn set_title(conn: &Connection, doc: DocId, title: &str) -> Result<()> {
    update(conn, doc, "title = ?2", title)
}

pub fn set_page_theme(conn: &Connection, doc: DocId, theme: PageTheme) -> Result<()> {
    update(conn, doc, "page_theme = ?2", theme.as_str())
}

/// "Xong" chỉ do người dùng xác nhận; `None` là bỏ xác nhận.
pub fn set_finished(conn: &Connection, doc: DocId, at: Option<i64>) -> Result<()> {
    update(conn, doc, "finished_at = ?2", at)
}

fn update(conn: &Connection, id: DocId, set: &str, v: impl rusqlite::ToSql) -> Result<()> {
    let n = exec(
        conn,
        &format!("UPDATE doc SET {set} WHERE id = ?1"),
        (id.0, v),
    )?;
    if n == 0 {
        return Err(Error::NotFound("PDF"));
    }
    Ok(())
}

/// Các trang từng làm PDFium sập, kèm số lần. Lấy trang không được tự vẽ bằng [`blocked_pages`].
pub fn crash_pages(conn: &Connection, doc: DocId) -> Result<Vec<(PageIx, u32)>> {
    let json: String = conn
        .prepare_cached("SELECT crash_pages FROM doc WHERE id = ?1")?
        .query_row([doc.0], |r| r.get(0))
        .optional()?
        .ok_or(Error::NotFound("PDF"))?;
    Ok(serde_json::from_str(&json)?)
}

/// Trang đã sập từ `PAGE_MAX_CRASHES` lần: chỉ vẽ khi người dùng bấm "Thử lại".
pub fn blocked_pages(conn: &Connection, doc: DocId) -> Result<Vec<PageIx>> {
    Ok(crash_pages(conn, doc)?
        .into_iter()
        .filter(|(_, n)| *n >= PAGE_MAX_CRASHES)
        .map(|(p, _)| p)
        .collect())
}

/// Cộng một lần sập, trả về số lần tới nay.
pub fn add_crash(conn: &Connection, doc: DocId, page: PageIx) -> Result<u32> {
    let mut pages = crash_pages(conn, doc)?;
    let n = match pages.iter_mut().find(|(p, _)| *p == page) {
        Some((_, n)) => {
            *n += 1;
            *n
        }
        None => {
            pages.push((page, 1));
            1
        }
    };
    update(
        conn,
        doc,
        "crash_pages = ?2",
        serde_json::to_string(&pages)?,
    )?;
    Ok(n)
}

/// Trang vẽ lại được sau "Thử lại".
pub fn clear_crash(conn: &Connection, doc: DocId, page: PageIx) -> Result<()> {
    let mut pages = crash_pages(conn, doc)?;
    pages.retain(|(p, _)| *p != page);
    update(
        conn,
        doc,
        "crash_pages = ?2",
        serde_json::to_string(&pages)?,
    )
}
