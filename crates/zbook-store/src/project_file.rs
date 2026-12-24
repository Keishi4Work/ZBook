//! `<thư mục project>/.zbook/project.json`: bản chép để mở lại project trên máy khác hoặc khi mất DB
//! (07 mục 3.1). `zbook.db` vẫn là nguồn thật.

use crate::doc::{self, NewDoc};
use crate::error::{Error, Result};
use crate::order::DOCS;
use crate::project;
use crate::util::{all, atomic, clean_path, exec, first, path_key, write_atomic};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use zbook_core::{DocHash, ProjectId};

pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFile {
    pub format: u32,
    pub id: String,
    pub name: String,
    /// Theo thứ tự người dùng xếp.
    pub docs: Vec<DocRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocRef {
    pub hash: DocHash,
    pub title: String,
    pub path: String,
    #[serde(default)]
    pub size: u64,
}

pub fn location(folder: &Path) -> PathBuf {
    folder.join(".zbook").join("project.json")
}

pub fn build(conn: &Connection, id: ProjectId) -> Result<ProjectFile> {
    let p = project::get(conn, id)?.ok_or(Error::NotFound("project"))?;
    let docs = doc::list(conn, id)?
        .into_iter()
        .map(|d| DocRef {
            hash: d.doc.hash,
            title: d.doc.title,
            path: d
                .path
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            size: d.doc.size,
        })
        .collect();
    Ok(ProjectFile {
        format: FORMAT,
        id: p.uuid,
        name: p.name,
        docs,
    })
}

/// Đọc `project.json`. `None` khi không có file; file hỏng hoặc của bản app mới hơn thì báo lỗi.
pub fn read(folder: &Path) -> Result<Option<ProjectFile>> {
    let path = location(folder);
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io(path)(e)),
    };
    let file: ProjectFile = serde_json::from_slice(&bytes)?;
    if file.format > FORMAT {
        return Err(Error::NewerSchema {
            db: "project.json",
            found: file.format,
            known: FORMAT,
        });
    }
    Ok(Some(file))
}

/// Ghi nguyên tử, bỏ qua khi nội dung không đổi. Không tạo lại thư mục project đã bị xóa.
pub fn write(folder: &Path, file: &ProjectFile) -> Result<()> {
    if !folder.is_dir() {
        return Err(Error::NotFound("thư mục project"));
    }
    let path = location(folder);
    let bytes = serde_json::to_vec_pretty(file)?;
    if let Ok(old) = fs::read(&path) {
        if old == bytes {
            return Ok(());
        }
        keep_foreign(&path, &old, file)?;
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(Error::io(dir))?;
    }
    write_atomic(&path, &bytes)
}

/// File đang có thuộc project khác, của bản app mới hơn, hoặc không đọc được: chép sang tên khác trước khi đè,
/// vì sau khi mất DB nó có thể là danh sách PDF duy nhất còn lại.
fn keep_foreign(path: &Path, old: &[u8], new: &ProjectFile) -> Result<()> {
    if serde_json::from_slice::<ProjectFile>(old)
        .is_ok_and(|f| f.id == new.id && f.format <= FORMAT)
    {
        return Ok(());
    }
    let tag = &blake3::hash(old).to_hex()[..8];
    write_atomic(&path.with_file_name(format!("project-cu-{tag}.json")), old)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderOpened {
    /// DB đã biết thư mục này; project từng bị gỡ thì được hồi sinh.
    Known,
    /// Dựng lại từ `project.json`. PDF nào không còn ở đường dẫn cũ sẽ hiện "Không tìm thấy file".
    Imported,
    /// Cùng project nhưng thư mục đã dời: chỉ đổi đường dẫn.
    Relocated,
    /// Thư mục thường, thành project mới mang tên thư mục.
    New,
}

/// Mở một thư mục bất kì thành project. `file` là kết quả của [`read`], đọc trước ở ngoài để luồng ghi DB không
/// phải chờ ổ đĩa. `project.json` chỉ được dùng khi DB chưa biết thư mục này.
///
/// `old_exists` cho biết thư mục cũ của cùng project còn không: còn nghĩa là người dùng đã **chép** thư mục, nên
/// bản này thành project riêng.
pub fn open_folder(
    conn: &Connection,
    folder: &Path,
    file: Option<&ProjectFile>,
    old_exists: impl Fn(&Path) -> bool,
    now: i64,
) -> Result<(ProjectId, FolderOpened)> {
    atomic(conn, || {
        if let Some(p) = project::find_by_folder(conn, folder)? {
            if p.removed_at.is_some() {
                project::restore(conn, p.id)?;
            }
            return Ok((p.id, FolderOpened::Known));
        }
        let Some(file) = file else {
            let name = folder
                .file_name()
                .map_or_else(|| clean_path(folder), |n| n.to_string_lossy().into_owned());
            let (id, _) = project::create(conn, &name, folder)?;
            return Ok((id, FolderOpened::New));
        };
        let same = first(
            conn,
            "SELECT id, folder FROM project WHERE uuid = ?1",
            [&file.id],
            |r| Ok((ProjectId(r.get(0)?), PathBuf::from(r.get::<_, String>(1)?))),
        )?;
        let uuid = match same {
            Some((id, old)) if !old_exists(&old) => {
                project::set_folder(conn, id, folder)?;
                project::restore(conn, id)?;
                return Ok((id, FolderOpened::Relocated));
            }
            Some(_) => None,
            None => Some(file.id.as_str()),
        };
        let (id, _) = project::create_with(conn, &file.name, folder, uuid)?;
        for d in &file.docs {
            import_doc(conn, id, d, now)?;
        }
        Ok((id, FolderOpened::Imported))
    })
}

/// Đường dẫn trong `project.json` chưa được kiểm trên máy này: `mtime = 0`, `seen_at = 0` để mọi lần thấy thật
/// đều mới hơn, và không chen lên trước đường dẫn DB đã biết.
fn import_doc(conn: &Connection, project: ProjectId, d: &DocRef, now: i64) -> Result<()> {
    if d.path.is_empty() || knows_path(conn, d)? {
        if let Some(id) = doc::find_by_hash(conn, &d.hash)? {
            return link(conn, project, id.0);
        }
        if d.path.is_empty() {
            exec(
                conn,
                "INSERT INTO doc(hash, title, size, added_at) VALUES(?1, ?2, ?3, ?4)",
                (d.hash.0, &d.title, d.size as i64, now),
            )?;
            return link(conn, project, conn.last_insert_rowid());
        }
    }
    let new = NewDoc {
        hash: d.hash,
        title: d.title.clone(),
        path: PathBuf::from(&d.path),
        size: d.size,
        mtime: 0,
    };
    let (id, _) = doc::add(conn, project, &new, now)?;
    exec(
        conn,
        "UPDATE doc_path SET seen_at = 0 WHERE doc_id = ?1 AND path = ?2",
        (id.0, clean_path(&new.path)),
    )?;
    Ok(())
}

fn knows_path(conn: &Connection, d: &DocRef) -> Result<bool> {
    let Some(id) = doc::find_by_hash(conn, &d.hash)? else {
        return Ok(false);
    };
    let key = path_key(&d.path);
    Ok(doc::paths(conn, id)?
        .iter()
        .any(|p| path_key(&p.path.to_string_lossy()) == key))
}

fn link(conn: &Connection, project: ProjectId, doc: i64) -> Result<()> {
    let key = DOCS.key_at_end(conn, project.0)?;
    exec(
        conn,
        "INSERT INTO project_doc(project_id, doc_id, sort_key) VALUES(?1, ?2, ?3)
         ON CONFLICT(project_id, doc_id) DO NOTHING",
        (project.0, doc, key),
    )?;
    Ok(())
}

// --- Theo dõi thay đổi ---

/// Cài trigger tạm trên kết nối ghi: mọi thay đổi ảnh hưởng tới `project.json` đánh dấu project tương ứng.
/// Nằm trong SQLite để giao dịch bị hoàn lại thì dấu cũng mất, và để không hàm ghi nào quên báo.
pub(crate) fn track_changes(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TEMP TABLE project_dirty(id INTEGER PRIMARY KEY);
         CREATE TEMP TRIGGER project_ins AFTER INSERT ON main.project BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(new.id); END;
         CREATE TEMP TRIGGER project_upd AFTER UPDATE OF name, folder, removed_at ON main.project BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(new.id); END;
         CREATE TEMP TRIGGER project_doc_ins AFTER INSERT ON main.project_doc BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(new.project_id); END;
         CREATE TEMP TRIGGER project_doc_upd AFTER UPDATE OF sort_key, removed_at ON main.project_doc BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(new.project_id); END;
         CREATE TEMP TRIGGER doc_upd AFTER UPDATE OF title ON main.doc BEGIN
           INSERT OR IGNORE INTO project_dirty SELECT project_id FROM project_doc WHERE doc_id = new.id; END;
         CREATE TEMP TRIGGER doc_path_ins AFTER INSERT ON main.doc_path BEGIN
           INSERT OR IGNORE INTO project_dirty SELECT project_id FROM project_doc WHERE doc_id = new.doc_id; END;
         CREATE TEMP TRIGGER doc_path_del AFTER DELETE ON main.doc_path BEGIN
           INSERT OR IGNORE INTO project_dirty SELECT project_id FROM project_doc WHERE doc_id = old.doc_id; END;",
    )?;
    Ok(())
}

pub(crate) fn has_changes(conn: &Connection) -> Result<bool> {
    Ok(
        first(conn, "SELECT 1 FROM temp.project_dirty LIMIT 1", [], |_| {
            Ok(())
        })?
        .is_some(),
    )
}

/// Lấy và xóa danh sách project đã đổi, kèm nội dung mới. Project đã gỡ thì để yên file của nó.
pub(crate) fn take_changes(conn: &Connection) -> Result<Vec<(PathBuf, ProjectFile)>> {
    atomic(conn, || {
        let ids = all(
            conn,
            "SELECT p.id FROM temp.project_dirty c JOIN main.project p ON p.id = c.id
             WHERE p.removed_at IS NULL",
            [],
            |r| r.get(0).map(ProjectId),
        )?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(p) = project::get(conn, id)? {
                out.push((p.folder, build(conn, id)?));
            }
        }
        exec(conn, "DELETE FROM temp.project_dirty", [])?;
        Ok(out)
    })
}
