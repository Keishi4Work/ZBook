//! PDF: danh tính theo hash, các đường dẫn đã thấy, và chỗ của nó trong từng project.

use crate::error::{Error, Result};
use crate::order::DOCS;
use crate::page::text_enum;
use crate::util::{all, atomic, clean_path, exec, first, path_key};
use rusqlite::{Connection, OptionalExtension, Row};
use std::path::{Path, PathBuf};
use zbook_core::tuning::PAGE_MAX_CRASHES;
use zbook_core::{DocHash, DocId, NoteId, PageIx, ProjectId};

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
            None => {
                exec(
                    conn,
                    "INSERT INTO doc(hash, title, size, added_at) VALUES(?1, ?2, ?3, ?4)",
                    (new.hash.0, &new.title, new.size as i64, now),
                )?;
                DocId(conn.last_insert_rowid())
            }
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
                let key = DOCS.key_at_end(conn, project.0)?;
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

/// Tìm PDF từ link `zbook://` trong note, vốn chỉ mang 8 byte đầu của hash.
pub fn find_by_prefix(conn: &Connection, prefix: [u8; 8]) -> Result<Option<DocId>> {
    let mut upper = [0xff; 32];
    upper[..8].copy_from_slice(&prefix);
    first(
        conn,
        "SELECT id FROM doc WHERE hash BETWEEN ?1 AND ?2 ORDER BY hash LIMIT 1",
        (prefix, upper),
        |r| r.get(0).map(DocId),
    )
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
               pd.sort_key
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
