//! Project trong `zbook.db`. Gỡ là gỡ mềm; thêm lại cùng thư mục thì hồi sinh dòng cũ (07 mục 3.1).

use crate::error::{Error, Result};
use crate::meta::new_uuid;
use crate::order::PROJECTS;
use crate::util::{all, atomic, clean_path, exec, first, path_key};
use rusqlite::{Connection, Row};
use std::path::{Path, PathBuf};
use zbook_core::ProjectId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub uuid: String,
    pub name: String,
    pub folder: PathBuf,
    pub opened_at: Option<i64>,
    pub removed_at: Option<i64>,
}

const COLS: &str = "id, uuid, name, folder, opened_at, removed_at";

fn row(r: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: ProjectId(r.get(0)?),
        uuid: r.get(1)?,
        name: r.get(2)?,
        folder: PathBuf::from(r.get::<_, String>(3)?),
        opened_at: r.get(4)?,
        removed_at: r.get(5)?,
    })
}

/// Tạo project gắn với `folder`. Thư mục đã từng là project thì hồi sinh dòng cũ, mang tên mới, và `true`.
pub fn create(conn: &Connection, name: &str, folder: &Path) -> Result<(ProjectId, bool)> {
    create_with(conn, name, folder, None)
}

pub(crate) fn create_with(
    conn: &Connection,
    name: &str,
    folder: &Path,
    uuid: Option<&str>,
) -> Result<(ProjectId, bool)> {
    let name = valid_name(name)?;
    atomic(conn, || {
        if let Some(old) = find_by_folder(conn, folder)? {
            exec(
                conn,
                "UPDATE project SET name = ?2, removed_at = NULL WHERE id = ?1",
                (old.id.0, name),
            )?;
            return Ok((old.id, true));
        }
        let key = PROJECTS.key_at_end(conn, 0)?;
        let uuid = uuid.map_or_else(new_uuid, str::to_owned);
        exec(
            conn,
            "INSERT INTO project(uuid, name, folder, sort_key) VALUES(?1, ?2, ?3, ?4)",
            (uuid, name, clean_path(folder), key),
        )?;
        Ok((ProjectId(conn.last_insert_rowid()), false))
    })
}

fn valid_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("tên project trống".into()));
    }
    Ok(name)
}

pub fn get(conn: &Connection, id: ProjectId) -> Result<Option<Project>> {
    first(
        conn,
        &format!("SELECT {COLS} FROM project WHERE id = ?1"),
        [id.0],
        row,
    )
}

/// Tìm theo thư mục, gồm cả project đã gỡ. Số project nhỏ nên so khóa ngay trong Rust.
pub fn find_by_folder(conn: &Connection, folder: &Path) -> Result<Option<Project>> {
    let key = path_key(&folder.to_string_lossy());
    Ok(all(conn, &format!("SELECT {COLS} FROM project"), [], row)?
        .into_iter()
        .find(|p| path_key(&p.folder.to_string_lossy()) == key))
}

/// Project chưa gỡ, theo thứ tự người dùng xếp.
pub fn list(conn: &Connection) -> Result<Vec<Project>> {
    all(
        conn,
        &format!("SELECT {COLS} FROM project WHERE removed_at IS NULL ORDER BY sort_key, id"),
        [],
        row,
    )
}

/// Mở gần nhất trước; project chưa mở lần nào thì không có.
pub fn recent(conn: &Connection, limit: usize) -> Result<Vec<Project>> {
    all(
        conn,
        &format!(
            "SELECT {COLS} FROM project WHERE removed_at IS NULL AND opened_at IS NOT NULL
             ORDER BY opened_at DESC, id DESC LIMIT ?1"
        ),
        [limit as i64],
        row,
    )
}

/// Đổi tên hiển thị. Thư mục giữ nguyên tên.
pub fn rename(conn: &Connection, id: ProjectId, name: &str) -> Result<()> {
    update(conn, id, "name = ?2", valid_name(name)?)
}

pub fn mark_opened(conn: &Connection, id: ProjectId, now: i64) -> Result<()> {
    update(conn, id, "opened_at = ?2", now)
}

/// Gỡ khỏi Zbook. Thư mục note, PDF và tiến độ còn nguyên.
pub fn remove(conn: &Connection, id: ProjectId, now: i64) -> Result<()> {
    update(conn, id, "removed_at = ?2", now)
}

/// Hoàn tác [`remove`].
pub fn restore(conn: &Connection, id: ProjectId) -> Result<()> {
    update(conn, id, "removed_at = ?2", None::<i64>)
}

/// Pane, tab, vị trí cuộn, mức zoom.
pub fn set_layout(conn: &Connection, id: ProjectId, layout_json: Option<&str>) -> Result<()> {
    update(conn, id, "layout_json = ?2", layout_json)
}

pub fn layout(conn: &Connection, id: ProjectId) -> Result<Option<String>> {
    Ok(first(
        conn,
        "SELECT layout_json FROM project WHERE id = ?1",
        [id.0],
        |r| r.get(0),
    )?
    .flatten())
}

/// Đặt ngay sau `after` trong danh sách (`None`: lên đầu).
pub fn place(conn: &Connection, id: ProjectId, after: Option<ProjectId>) -> Result<()> {
    PROJECTS.place(conn, 0, id.0, after.map(|p| p.0))
}

/// Thư mục project bị dời sang chỗ khác.
pub fn set_folder(conn: &Connection, id: ProjectId, folder: &Path) -> Result<()> {
    update(conn, id, "folder = ?2", clean_path(folder))
}

fn update(conn: &Connection, id: ProjectId, set: &str, v: impl rusqlite::ToSql) -> Result<()> {
    let n = exec(
        conn,
        &format!("UPDATE project SET {set} WHERE id = ?1"),
        (id.0, v),
    )?;
    if n == 0 {
        return Err(Error::NotFound("project"));
    }
    Ok(())
}
