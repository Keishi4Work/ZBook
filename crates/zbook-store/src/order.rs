//! Thứ tự do người dùng kéo xếp: khóa dạng phân số, kéo một dòng chỉ sửa một dòng.

use crate::error::{Error, Result};
use crate::util::{all, atomic, exec, first};
use rusqlite::Connection;
use zbook_core::ProjectId;
use zbook_core::workspace::sort_key_between;

/// Bảng có cột `sort_key`, thu hẹp vào các dòng cùng danh sách với `?1`.
pub(crate) struct Ordered {
    pub table: &'static str,
    /// Cột khóa của phần tử trong danh sách.
    pub item: &'static str,
    /// Điều kiện chọn danh sách, dùng `?1`.
    pub list: &'static str,
}

pub(crate) const PROJECTS: Ordered = Ordered {
    table: "project",
    item: "id",
    list: "?1 = 0",
};
pub(crate) const DOCS: Ordered = Ordered {
    table: "project_doc",
    item: "doc_id",
    list: "project_id = ?1",
};
pub(crate) const NOTES: Ordered = Ordered {
    table: "note",
    item: "id",
    list: "project_id = ?1 AND removed_at IS NULL",
};
pub(crate) const FOLDERS: Ordered = Ordered {
    table: "folder",
    item: "id",
    list: "project_id = ?1",
};

/// Thư mục, PDF và note của một project chung một thứ tự, để người dùng xếp chúng xen kẽ được. PDF đã gỡ cũng tính, vì
/// hoàn tác thì nó về chỗ cũ.
const TREE: [Ordered; 3] = [FOLDERS, DOCS, NOTES];

/// Khóa cho thứ mới thêm vào cây của project.
pub(crate) fn end_of_tree(conn: &Connection, project: ProjectId) -> Result<String> {
    let mut last: Option<String> = None;
    for list in &TREE {
        last = last.max(list.last_key(conn, project.0)?);
    }
    Ok(sort_key_between(last.as_deref(), None))
}

/// Chia lại khóa cho cả cây: thư mục, rồi PDF, rồi note, giữ thứ tự đang có của từng loại. Dùng khi ba loại còn xếp
/// riêng, tức mỗi loại có dãy khóa của mình.
pub(crate) fn join_tree(conn: &Connection, project: ProjectId) -> Result<()> {
    atomic(conn, || {
        let mut last: Option<String> = None;
        for list in &TREE {
            for (id, _) in list.others(conn, project.0, NOTHING)? {
                let key = sort_key_between(last.as_deref(), None);
                list.set_key(conn, project.0, id, &key)?;
                last = Some(key);
            }
        }
        Ok(())
    })
}

/// Không dòng nào có số này.
const NOTHING: i64 = -1;

impl Ordered {
    fn last_key(&self, conn: &Connection, list: i64) -> Result<Option<String>> {
        let sql = format!(
            "SELECT max(sort_key) FROM {} WHERE {}",
            self.table, self.list
        );
        Ok(first(conn, &sql, [list], |r| r.get(0))?.flatten())
    }

    /// Khóa cho phần tử thêm vào cuối danh sách.
    pub(crate) fn key_at_end(&self, conn: &Connection, list: i64) -> Result<String> {
        let last = self.last_key(conn, list)?;
        Ok(sort_key_between(last.as_deref(), None))
    }

    /// Đặt `item` ngay sau `after` (`None`: lên đầu).
    pub(crate) fn place(
        &self,
        conn: &Connection,
        list: i64,
        item: i64,
        after: Option<i64>,
    ) -> Result<()> {
        if after == Some(item) {
            return Ok(());
        }
        atomic(conn, || {
            let mut others = self.others(conn, list, item)?;
            // Hai dòng trùng khóa thì không chen vào giữa được: chia lại cả danh sách một lần.
            if others.windows(2).any(|w| w[0].1 >= w[1].1) {
                self.rekey(conn, list, &others)?;
                others = self.others(conn, list, item)?;
            }
            let at = match after {
                None => 0,
                Some(a) => {
                    1 + others
                        .iter()
                        .position(|(id, _)| *id == a)
                        .ok_or(Error::NotFound("mục đứng trước"))?
                }
            };
            let before = at.checked_sub(1).map(|i| others[i].1.as_str());
            let next = others.get(at).map(|(_, k)| k.as_str());
            let n = self.set_key(conn, list, item, &sort_key_between(before, next))?;
            if n == 0 {
                return Err(Error::NotFound("mục cần xếp"));
            }
            Ok(())
        })
    }

    fn others(&self, conn: &Connection, list: i64, item: i64) -> Result<Vec<(i64, String)>> {
        all(
            conn,
            &format!(
                "SELECT {0}, sort_key FROM {1} WHERE {2} AND {0} <> ?2 ORDER BY sort_key, {0}",
                self.item, self.table, self.list
            ),
            (list, item),
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    fn rekey(&self, conn: &Connection, list: i64, items: &[(i64, String)]) -> Result<()> {
        let mut last: Option<String> = None;
        for (id, _) in items {
            let key = sort_key_between(last.as_deref(), None);
            self.set_key(conn, list, *id, &key)?;
            last = Some(key);
        }
        Ok(())
    }

    fn set_key(&self, conn: &Connection, list: i64, item: i64, key: &str) -> Result<usize> {
        exec(
            conn,
            &format!(
                "UPDATE {} SET sort_key = ?3 WHERE {} AND {} = ?2",
                self.table, self.list, self.item
            ),
            (list, item, key),
        )
    }
}
