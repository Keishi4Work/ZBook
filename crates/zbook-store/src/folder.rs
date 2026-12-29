//! Thư mục người dùng xếp trong project. Một cây chung cho PDF và note.
//!
//! Note nằm đúng trong thư mục thật trên đĩa, nên thư mục của nó đọc từ `note.rel_path`. PDF không dời đi đâu: chỗ
//! của nó là `project_doc.folder_id`. Module này chỉ sửa kho; dời file là việc của [`crate::notes`].

use crate::error::{Error, Result};
use crate::util::{all, atomic, exec, first, note_key};
use crate::{note, order};
use rusqlite::{Connection, Row};
use zbook_core::{DocId, FolderId, ProjectId};

/// Lồng sâu nhất. Sâu hơn thì tên không còn chỗ hiện trong sidebar.
pub const MAX_DEPTH: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: FolderId,
    pub project: ProjectId,
    /// Tính từ thư mục project, dấu phân cách là `/`.
    pub rel_path: String,
    pub sort_key: String,
}

impl Folder {
    pub fn name(&self) -> &str {
        self.rel_path
            .rsplit_once('/')
            .map_or(&self.rel_path, |(_, n)| n)
    }

    pub fn parent_path(&self) -> Option<&str> {
        parent(&self.rel_path)
    }
}

/// Thư mục chứa một đường dẫn trong project. `None`: nằm ngay trong thư mục project.
pub fn parent(rel_path: &str) -> Option<&str> {
    rel_path.rsplit_once('/').map(|(dir, _)| dir)
}

pub fn join(parent: Option<&str>, name: &str) -> String {
    match parent {
        Some(dir) => format!("{dir}/{name}"),
        None => name.to_owned(),
    }
}

/// `path` nằm trong `dir`, ở bất kì cấp nào, không kể chính nó.
pub fn is_inside(path: &str, dir: &str) -> bool {
    let (path, dir) = (note_key(path), note_key(dir));
    path.strip_prefix(&dir).is_some_and(|r| r.starts_with('/'))
}

/// Đường dẫn dùng được cho một thư mục: tương đối, không có `..`, không ẩn, không quá sâu. `project.json` có thể do
/// người khác gửi tới, nên không được để nó dẫn ra ngoài thư mục project.
pub fn is_valid(rel_path: &str) -> bool {
    let ok = |s: &str| {
        !s.trim().is_empty()
            && !s.starts_with('.')
            && !s.contains(['\\', '\0'])
            // `C:` trên Windows là ổ đĩa, còn trên Linux là tên thường
            && !(cfg!(windows) && s.contains(':'))
    };
    rel_path.split('/').count() <= MAX_DEPTH && rel_path.split('/').all(ok)
}

const COLS: &str = "id, project_id, rel_path, sort_key";

fn row(r: &Row<'_>) -> rusqlite::Result<Folder> {
    Ok(Folder {
        id: FolderId(r.get(0)?),
        project: ProjectId(r.get(1)?),
        rel_path: r.get(2)?,
        sort_key: r.get(3)?,
    })
}

/// Mọi thư mục của project, theo thứ tự người dùng xếp, không theo cấp.
pub fn list(conn: &Connection, project: ProjectId) -> Result<Vec<Folder>> {
    all(
        conn,
        &format!("SELECT {COLS} FROM folder WHERE project_id = ?1 ORDER BY sort_key, id"),
        [project.0],
        row,
    )
}

pub fn get(conn: &Connection, id: FolderId) -> Result<Option<Folder>> {
    first(
        conn,
        &format!("SELECT {COLS} FROM folder WHERE id = ?1"),
        [id.0],
        row,
    )
}

/// Không phân biệt hoa thường, như note.
pub fn find(conn: &Connection, project: ProjectId, rel_path: &str) -> Result<Option<Folder>> {
    first(
        conn,
        &format!("SELECT {COLS} FROM folder WHERE project_id = ?1 AND path_key = ?2"),
        (project.0, note_key(rel_path)),
        row,
    )
}

/// Tạo thư mục ở cuối danh sách, cùng mọi thư mục cha còn thiếu. Đã có thì trả về nó.
pub fn ensure(conn: &Connection, project: ProjectId, rel_path: &str) -> Result<FolderId> {
    if !is_valid(rel_path) {
        return Err(Error::Invalid(format!(
            "không dùng được thư mục “{rel_path}”"
        )));
    }
    atomic(conn, || {
        if let Some(f) = find(conn, project, rel_path)? {
            return Ok(f.id);
        }
        if let Some(dir) = parent(rel_path) {
            ensure(conn, project, dir)?;
        }
        let key = order::end_of_tree(conn, project)?;
        exec(
            conn,
            "INSERT INTO folder(project_id, rel_path, path_key, sort_key) VALUES(?1, ?2, ?3, ?4)",
            (project.0, rel_path, note_key(rel_path), key),
        )?;
        Ok(FolderId(conn.last_insert_rowid()))
    })
}

/// Tạo lại thư mục vừa gỡ với đúng số cũ, để nơi nhận file mới và mọi chỗ nhớ nó còn đúng. Số đã có chủ thì như
/// [`ensure`].
pub fn bring_back(
    conn: &Connection,
    project: ProjectId,
    rel_path: &str,
    id: FolderId,
) -> Result<FolderId> {
    atomic(conn, || {
        if get(conn, id)?.is_some() || find(conn, project, rel_path)?.is_some() {
            return ensure(conn, project, rel_path);
        }
        let new = ensure(conn, project, rel_path)?;
        exec(
            conn,
            "UPDATE folder SET id = ?2 WHERE id = ?1",
            (new.0, id.0),
        )?;
        Ok(id)
    })
}

/// Nơi nhận file mới khi người dùng không chọn thư mục nào. `None`: ngay trong thư mục project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Homes {
    pub pdf: Option<FolderId>,
    pub note: Option<FolderId>,
}

pub fn homes(conn: &Connection, project: ProjectId) -> Result<Homes> {
    let live = "(SELECT f.id FROM folder f WHERE f.project_id = p.id AND f.id = ";
    let found = first(
        conn,
        &format!(
            "SELECT {live} p.pdf_folder_id), {live} p.note_folder_id) FROM project p WHERE p.id = ?1"
        ),
        [project.0],
        |r| {
            Ok(Homes {
                pdf: r.get::<_, Option<i64>>(0)?.map(FolderId),
                note: r.get::<_, Option<i64>>(1)?.map(FolderId),
            })
        },
    )?;
    Ok(found.unwrap_or_default())
}

/// Đặt nơi nhận file mới. Từ đây project là một cây.
pub fn set_homes(conn: &Connection, project: ProjectId, homes: Homes) -> Result<()> {
    exec(
        conn,
        "UPDATE project SET pdf_folder_id = ?2, note_folder_id = ?3, one_tree = 1 WHERE id = ?1",
        (project.0, homes.pdf.map(|f| f.0), homes.note.map(|f| f.0)),
    )?;
    Ok(())
}

/// `false`: project của bản app còn xếp PDF và note riêng, chưa mở lại lần nào.
pub fn is_one_tree(conn: &Connection, project: ProjectId) -> Result<bool> {
    let set = first(
        conn,
        "SELECT one_tree FROM project WHERE id = ?1",
        [project.0],
        |r| r.get(0),
    )?;
    Ok(set.unwrap_or(false))
}

/// Số PDF chưa nằm trong thư mục nào.
pub fn loose_docs(conn: &Connection, project: ProjectId) -> Result<usize> {
    let n = first(
        conn,
        "SELECT count(*) FROM project_doc
         WHERE project_id = ?1 AND folder_id IS NULL AND removed_at IS NULL",
        [project.0],
        |r| r.get::<_, i64>(0),
    )?;
    Ok(n.unwrap_or(0) as usize)
}

/// Bước cuối khi đổi project của bản cũ thành một cây: PDF còn ở ngoài vào `homes.pdf`, và ba loại chung một thứ tự.
/// Cả PDF đã gỡ cũng vào, để hoàn tác thì nó về cạnh các PDF khác.
pub fn make_one_tree(conn: &Connection, project: ProjectId, homes: Homes) -> Result<()> {
    atomic(conn, || {
        if let Some(pdf) = homes.pdf {
            exec(
                conn,
                "UPDATE project_doc SET folder_id = ?2 WHERE project_id = ?1 AND folder_id IS NULL",
                (project.0, pdf.0),
            )?;
        }
        order::join_tree(conn, project)?;
        set_homes(conn, project, homes)
    })
}

/// Đổi tên hoặc dời sang thư mục cha khác, kéo theo mọi thư mục con và note bên trong. Gọi sau khi thư mục thật trên
/// đĩa đã đổi. Tên mới đang có thì báo lỗi.
pub fn rename(conn: &Connection, id: FolderId, to: &str) -> Result<()> {
    atomic(conn, || {
        let old = get(conn, id)?.ok_or(Error::NotFound("thư mục"))?;
        if is_inside(to, &old.rel_path) || !is_valid(to) {
            return Err(Error::Invalid(format!("không dời được thư mục vào “{to}”")));
        }
        if find(conn, old.project, to)?.is_some_and(|f| f.id != id) {
            return Err(Error::Invalid("tên thư mục đã có".into()));
        }
        if let Some(dir) = parent(to) {
            ensure(conn, old.project, dir)?;
        }
        let tail = |path: &str| path.get(old.rel_path.len()..).map(|t| format!("{to}{t}"));
        // Khóa đổi hoa thường có thể khác độ dài với tên, nên cắt theo tên, không theo khóa
        for f in list(conn, old.project)? {
            let new = match f.id == id {
                true => Some(to.to_owned()),
                false if is_inside(&f.rel_path, &old.rel_path) => tail(&f.rel_path),
                false => continue,
            };
            let new = new.ok_or_else(|| Error::Invalid("thư mục con sai đường dẫn".into()))?;
            if !is_valid(&new) {
                return Err(Error::Invalid(format!("thư mục lồng quá {MAX_DEPTH} cấp")));
            }
            exec(
                conn,
                "UPDATE folder SET rel_path = ?2, path_key = ?3 WHERE id = ?1",
                (f.id.0, &new, note_key(&new)),
            )?;
        }
        for n in note::list(conn, old.project)? {
            if is_inside(&n.rel_path, &old.rel_path)
                && let Some(new) = tail(&n.rel_path)
            {
                note::rename(conn, n.id, &new, &n.title)?;
            }
        }
        Ok(())
    })
}

/// Thư mục này, với mọi thư mục con, có nằm được ở `to` không. Hỏi trước khi dời trên đĩa.
pub fn check(conn: &Connection, id: FolderId, to: &str) -> Result<()> {
    let old = get(conn, id)?.ok_or(Error::NotFound("thư mục"))?;
    if is_inside(to, &old.rel_path) || !is_valid(to) {
        return Err(Error::Invalid(format!("không dời được thư mục vào “{to}”")));
    }
    let levels = |path: &str| path.split('/').count();
    let inside = list(conn, old.project)?.into_iter();
    let deepest = inside
        .filter(|f| is_inside(&f.rel_path, &old.rel_path))
        .map(|f| levels(&f.rel_path) - levels(&old.rel_path))
        .max()
        .unwrap_or(0);
    if levels(to) + deepest > MAX_DEPTH {
        return Err(Error::Invalid(format!("thư mục lồng quá {MAX_DEPTH} cấp")));
    }
    Ok(())
}

pub fn set_sort_key(conn: &Connection, id: FolderId, key: &str) -> Result<()> {
    let n = exec(
        conn,
        "UPDATE folder SET sort_key = ?2 WHERE id = ?1",
        (id.0, key),
    )?;
    if n == 0 {
        return Err(Error::NotFound("thư mục"));
    }
    Ok(())
}

/// Đặt PDF vào thư mục (`None`: ngay trong project). `key` là khóa thứ tự mới; không có thì về cuối.
pub fn put_doc(
    conn: &Connection,
    project: ProjectId,
    doc: DocId,
    folder: Option<FolderId>,
    key: Option<&str>,
) -> Result<()> {
    atomic(conn, || {
        if let Some(id) = folder
            && get(conn, id)?.is_none_or(|f| f.project != project)
        {
            return Err(Error::NotFound("thư mục"));
        }
        let key = match key {
            Some(key) => key.to_owned(),
            None => order::end_of_tree(conn, project)?,
        };
        let n = exec(
            conn,
            "UPDATE project_doc SET folder_id = ?3, sort_key = ?4 WHERE project_id = ?1 AND doc_id = ?2",
            (project.0, doc.0, folder.map(|f| f.0), key),
        )?;
        if n == 0 {
            return Err(Error::NotFound("PDF trong project"));
        }
        Ok(())
    })
}

/// Bỏ thư mục. PDF bên trong, kể cả PDF đã gỡ còn hoàn tác được, chuyển ra thư mục cha. Còn thư mục con hay note thì
/// báo lỗi: chúng nằm trên đĩa nên phải dời trước.
pub fn remove(conn: &Connection, id: FolderId) -> Result<()> {
    atomic(conn, || {
        let old = get(conn, id)?.ok_or(Error::NotFound("thư mục"))?;
        let inside = |p: &str| is_inside(p, &old.rel_path);
        if list(conn, old.project)?.iter().any(|f| inside(&f.rel_path))
            || (note::list(conn, old.project)?.iter()).any(|n| inside(&n.rel_path))
        {
            return Err(Error::Invalid("thư mục còn thứ bên trong".into()));
        }
        let up = match old.parent_path() {
            Some(dir) => find(conn, old.project, dir)?.map(|f| f.id.0),
            None => None,
        };
        exec(
            conn,
            "UPDATE project_doc SET folder_id = ?2 WHERE folder_id = ?1",
            (id.0, up),
        )?;
        exec(conn, "DELETE FROM folder WHERE id = ?1", [id.0])?;
        Ok(())
    })
}

/// Thư mục không còn gì bên trong: không PDF, không note, không thư mục con.
pub fn empty(conn: &Connection, project: ProjectId) -> Result<Vec<Folder>> {
    let folders = list(conn, project)?;
    let notes = note::list(conn, project)?;
    let mut out = Vec::new();
    for f in &folders {
        let docs = first(
            conn,
            "SELECT 1 FROM project_doc WHERE folder_id = ?1 LIMIT 1",
            [f.id.0],
            |_| Ok(()),
        )?;
        let inside = |p: &str| is_inside(p, &f.rel_path);
        if docs.is_none()
            && !folders.iter().any(|o| inside(&o.rel_path))
            && !notes.iter().any(|n| inside(&n.rel_path))
        {
            out.push(f.clone());
        }
    }
    Ok(out)
}
