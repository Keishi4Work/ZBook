//! `<thư mục project>/.zbook/project.json`: bản chép để mở lại project trên máy khác hoặc khi mất DB
//! (07 mục 3.1). `zbook.db` vẫn là nguồn thật.

use crate::doc::{self, NewDoc};
use crate::error::{Error, Result};
use crate::util::{all, atomic, clean_path, exec, first, path_key, write_atomic};
use crate::{folder, note, order, project};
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
    /// Đường dẫn các thư mục trong project, theo thứ tự người dùng xếp. Bản app cũ không biết trường này và bỏ qua nó.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<String>,
    /// Thư mục nhận PDF mới và ghi chú mới, trong số [`Self::folders`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_folder: Option<String>,
    /// Đã xếp thành một cây, xem [`folder::is_one_tree`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub one_tree: bool,
}

fn is_false(b: &bool) -> bool {
    !b
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocRef {
    pub hash: DocHash,
    pub title: String,
    pub path: String,
    #[serde(default)]
    pub size: u64,
    /// Một trong [`ProjectFile::folders`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

pub fn location(folder: &Path) -> PathBuf {
    folder.join(".zbook").join("project.json")
}

pub fn build(conn: &Connection, id: ProjectId) -> Result<ProjectFile> {
    let p = project::get(conn, id)?.ok_or(Error::NotFound("project"))?;
    let folders = folder::list(conn, id)?;
    let path_of = |id| {
        let found = folders.iter().find(|f| Some(f.id) == id);
        found.map(|f| f.rel_path.clone())
    };
    let docs = doc::list(conn, id)?
        .into_iter()
        .map(|d| DocRef {
            folder: path_of(d.folder),
            hash: d.doc.hash,
            title: d.doc.title,
            path: d
                .path
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            size: d.doc.size,
        })
        .collect();
    let homes = folder::homes(conn, id)?;
    Ok(ProjectFile {
        pdf_folder: path_of(homes.pdf),
        note_folder: path_of(homes.note),
        one_tree: folder::is_one_tree(conn, id)?,
        format: FORMAT,
        id: p.uuid,
        name: p.name,
        docs,
        folders: folders.into_iter().map(|f| f.rel_path).collect(),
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
///
/// `removed` là các PDF người dùng đã gỡ khỏi project. File cũ nhắc tới PDF nào ngoài `file` và `removed` thì nó
/// biết nhiều hơn DB (vừa khôi phục bản sao lưu cũ), nên được chép lại trước khi đè.
pub fn write(folder: &Path, file: &ProjectFile, removed: &[DocHash]) -> Result<()> {
    if !folder.is_dir() {
        return Err(Error::NotFound("thư mục project"));
    }
    let path = location(folder);
    let bytes = serde_json::to_vec_pretty(file)?;
    match fs::read(&path) {
        Ok(old) if old == bytes => return Ok(()),
        Ok(old) => keep_foreign(&path, &old, file, removed)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        // Không đọc được thì không biết sắp đè lên cái gì.
        Err(e) => return Err(Error::io(path)(e)),
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(Error::io(dir))?;
    }
    write_atomic(&path, &bytes)
}

/// File đang có thuộc project khác, của bản app mới hơn, không hiểu được, có PDF mà DB không biết, hoặc biết chỗ để
/// của một PDF mà DB không biết: chép sang tên khác trước khi đè, vì sau khi mất DB nó có thể là danh sách PDF duy nhất còn lại.
fn keep_foreign(path: &Path, old: &[u8], new: &ProjectFile, removed: &[DocHash]) -> Result<()> {
    let known = |old: &DocRef| {
        let same = |d: &&DocRef| d.hash == old.hash;
        removed.contains(&old.hash)
            || (new.docs.iter().find(same))
                .is_some_and(|d| !d.path.is_empty() || old.path.is_empty())
    };
    if serde_json::from_slice::<ProjectFile>(old)
        .is_ok_and(|f| f.id == new.id && f.format <= FORMAT && f.docs.iter().all(known))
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
            if let Some(file) = file {
                merge(conn, &p, file, now)?;
            }
            return Ok((p.id, FolderOpened::Known));
        }
        let folder_name = || {
            folder
                .file_name()
                .map_or_else(|| clean_path(folder), |n| n.to_string_lossy().into_owned())
        };
        let Some(file) = file else {
            let (id, _) = project::create(conn, &folder_name(), folder)?;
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
                let p = project::get(conn, id)?.ok_or(Error::NotFound("project"))?;
                merge(conn, &p, file, now)?;
                return Ok((id, FolderOpened::Relocated));
            }
            Some(_) => None,
            None => Some(file.id.as_str()),
        };
        let name = match file.name.trim() {
            "" => folder_name(),
            name => name.to_owned(),
        };
        let (id, _) = project::create_with(conn, &name, folder, uuid)?;
        for path in file.folders.iter().filter(|f| folder::is_valid(f)) {
            folder::ensure(conn, id, path)?;
        }
        for d in &file.docs {
            import_doc(conn, id, d, now)?;
        }
        if file.one_tree {
            let find = |path: &str| folder::find(conn, id, path);
            let at = |path: &Option<String>| path.as_deref().map(find).transpose();
            let homes = folder::Homes {
                pdf: at(&file.pdf_folder)?.flatten().map(|f| f.id),
                note: at(&file.note_folder)?.flatten().map(|f| f.id),
            };
            folder::set_homes(conn, id, homes)?;
        }
        Ok((id, FolderOpened::Imported))
    })
}

/// Thêm các PDF có trong `file` mà DB chưa từng thấy ở project này, kể cả đã gỡ hay đã thay bằng bản mới: DB vừa
/// khôi phục từ bản sao lưu cũ thì `project.json` mới hơn nó.
fn merge(conn: &Connection, p: &project::Project, file: &ProjectFile, now: i64) -> Result<()> {
    if file.id != p.uuid {
        return Ok(());
    }
    for d in &file.docs {
        let seen = first(
            conn,
            "SELECT 1 FROM project_doc l JOIN doc d ON d.id = l.doc_id
             WHERE l.project_id = ?1 AND (d.hash = ?2
               OR EXISTS(SELECT 1 FROM doc_alias a WHERE a.hash = ?2 AND a.doc_id = d.id))",
            (p.id.0, d.hash.0),
            |_| Ok(()),
        )?;
        if seen.is_none() {
            import_doc(conn, p.id, d, now)?;
        }
    }
    Ok(())
}

/// Gọi khi mở project, với `on_disk` là kết quả của [`read`]: gộp PDF mà chỉ file biết, rồi đặt lịch ghi lại file
/// nếu nó thiếu hoặc cũ. Chỉ chạy được trong [`Store::user`](crate::Store::user).
pub fn refresh(
    conn: &Connection,
    id: ProjectId,
    on_disk: Option<&ProjectFile>,
    now: i64,
) -> Result<()> {
    atomic(conn, || {
        let p = project::get(conn, id)?.ok_or(Error::NotFound("project"))?;
        if let Some(file) = on_disk {
            merge(conn, &p, file, now)?;
        }
        if on_disk != Some(&build(conn, id)?) {
            exec(
                conn,
                "INSERT OR IGNORE INTO temp.project_dirty VALUES(?1)",
                [id.0],
            )?;
        }
        Ok(())
    })
}

/// File có thể do người khác gửi tới. Đường dẫn tương đối thì không biết tính từ đâu; đường dẫn mạng thì chỉ
/// kiểm "còn file không" cũng đã nối ra máy lạ. Windows coi `/` và `\` như nhau, và `\??\` cũng dẫn tới đường dẫn mạng.
fn usable_path(path: &str) -> bool {
    let mut start = path.chars().map(|c| if c == '\\' { '/' } else { c });
    let network = match (start.next(), start.next()) {
        (Some('/'), Some(second)) => matches!(second, '/' | '?'),
        _ => false,
    };
    !network && Path::new(path).has_root()
}

/// Đường dẫn trong `project.json` chưa được kiểm trên máy này: `mtime = 0`, `seen_at = 0` để mọi lần thấy thật
/// đều mới hơn, và không chen lên trước đường dẫn DB đã biết.
fn import_doc(conn: &Connection, project: ProjectId, d: &DocRef, now: i64) -> Result<()> {
    add_doc(conn, project, d, now)?;
    let Some(path) = d.folder.as_deref().filter(|f| folder::is_valid(f)) else {
        return Ok(());
    };
    let (Some(doc), dir) = (
        doc::find_by_hash(conn, &d.hash)?,
        folder::ensure(conn, project, path)?,
    ) else {
        return Ok(());
    };
    exec(
        conn,
        "UPDATE project_doc SET folder_id = ?3 WHERE project_id = ?1 AND doc_id = ?2",
        (project.0, doc.0, dir.0),
    )?;
    Ok(())
}

fn add_doc(conn: &Connection, project: ProjectId, d: &DocRef, now: i64) -> Result<()> {
    let no_path = !usable_path(&d.path);
    if no_path || knows_path(conn, d)? {
        if let Some(id) = doc::find_by_hash(conn, &d.hash)? {
            return link(conn, project, id.0);
        }
        if no_path {
            let id = doc::insert(conn, &d.hash, &d.title, d.size, now)?;
            return link(conn, project, id.0);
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
    let key = order::end_of_tree(conn, project)?;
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
         CREATE TEMP TRIGGER project_upd AFTER UPDATE OF name, folder, removed_at, pdf_folder_id, note_folder_id, one_tree
             ON main.project BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(new.id); END;
         CREATE TEMP TRIGGER project_doc_ins AFTER INSERT ON main.project_doc BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(new.project_id); END;
         CREATE TEMP TRIGGER project_doc_upd AFTER UPDATE OF sort_key, removed_at, folder_id ON main.project_doc BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(new.project_id); END;
         CREATE TEMP TRIGGER folder_ins AFTER INSERT ON main.folder BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(new.project_id); END;
         CREATE TEMP TRIGGER folder_upd AFTER UPDATE OF rel_path, sort_key ON main.folder BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(new.project_id); END;
         CREATE TEMP TRIGGER folder_del AFTER DELETE ON main.folder BEGIN
           INSERT OR IGNORE INTO project_dirty VALUES(old.project_id); END;
         CREATE TEMP TRIGGER doc_upd AFTER UPDATE OF title, hash ON main.doc BEGIN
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

/// Project có ghi chú mà thư mục trống trơn: ổ của nó chưa gắn, chỉ còn điểm gắn. Không được ghi gì vào đó, cũng
/// không được coi là người dùng đã xóa hết ghi chú. Thư mục không còn hoặc không đọc được cũng vậy: ổ có thể vừa
/// tháo ra giữa lúc đang quét.
pub fn looks_unmounted(folder: &Path) -> bool {
    fs::read_dir(folder).map_or(true, |mut entries| entries.next().is_none())
}

/// Một `project.json` cần ghi; ba trường đầu là tham số của [`write`].
pub(crate) struct Change {
    pub folder: PathBuf,
    pub file: ProjectFile,
    pub removed: Vec<DocHash>,
    pub has_notes: bool,
}

/// Lấy và xóa danh sách project đã đổi, kèm nội dung mới. Project đã gỡ thì để yên file của nó.
pub(crate) fn take_changes(conn: &Connection) -> Result<Vec<Change>> {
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
                out.push(Change {
                    folder: p.folder,
                    file: build(conn, id)?,
                    removed: all(
                        conn,
                        "SELECT d.hash FROM project_doc l JOIN doc d ON d.id = l.doc_id
                         WHERE l.project_id = ?1 AND l.removed_at IS NOT NULL
                         UNION SELECT a.hash FROM project_doc l JOIN doc_alias a ON a.doc_id = l.doc_id
                         WHERE l.project_id = ?1",
                        [id.0],
                        |r| r.get(0).map(DocHash),
                    )?,
                    has_notes: !note::list(conn, id)?.is_empty(),
                });
            }
        }
        exec(conn, "DELETE FROM temp.project_dirty", [])?;
        Ok(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_is_gone_is_not_an_empty_project() {
        let dir = std::env::temp_dir().join(format!("zbook-unmounted-{}", std::process::id()));
        assert!(looks_unmounted(&dir));
        fs::create_dir_all(&dir).unwrap();
        assert!(looks_unmounted(&dir));
        fs::write(dir.join("Một.md"), "").unwrap();
        assert!(!looks_unmounted(&dir));
        fs::remove_dir_all(&dir).unwrap();
    }
}
