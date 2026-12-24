//! Chỉ mục toàn văn sau một trait, để sau này thay FTS5 bằng Tantivy mà không đổi nơi gọi (07 mục 6.1).

use crate::error::Result;
use crate::util::{all, exec, first};
use rusqlite::Connection;
use std::collections::HashSet;
use zbook_core::query::{Column, Query};
use zbook_core::text::normalize::{Form, normalize_str};
use zbook_core::tuning::PAGES_PER_DOC;
use zbook_core::{DocId, PageIx, ProjectId};

/// Phạm vi tìm. `Project` và `All` chỉ gồm PDF chưa bị gỡ.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Doc(DocId),
    Project(ProjectId),
    All,
}

/// Một trang khớp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageHit {
    pub doc: DocId,
    pub page: PageIx,
    /// Khớp đúng dấu người dùng gõ. Ô tìm không dấu thì luôn là `false`.
    pub accent_exact: bool,
}

/// Trang khớp kèm điểm; càng nhỏ càng khớp, như `rank` của FTS5.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scored {
    pub hit: PageHit,
    pub score: f64,
}

/// Khớp theo cụm (S1, S2) hay chỉ cần có đủ các từ (S3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    Phrase,
    AllTerms,
}

pub trait TextIndex {
    /// Ghi đè nội dung chỉ mục của một trang.
    fn put(&self, doc: DocId, page: PageIx, text: &str) -> Result<()>;

    fn remove(&self, doc: DocId, page: PageIx) -> Result<()>;

    /// Bước S1: trang khớp cụm, không xếp hạng, đúng dấu trước, tối đa `limit`.
    fn first(&self, query: &Query, scope: Scope, limit: usize) -> Result<Vec<PageHit>>;

    /// Mọi trang khớp kèm điểm, thứ tự bất kì, mỗi trang một lần.
    fn scored(&self, query: &Query, scope: Scope, how: Match) -> Result<Vec<Scored>>;
}

/// `doc_id * 100000 + page`.
pub fn page_id(doc: DocId, page: PageIx) -> i64 {
    doc.0 * PAGES_PER_DOC + i64::from(page.0)
}

pub(crate) fn split_page_id(id: i64) -> (DocId, PageIx) {
    (
        DocId(id.div_euclid(PAGES_PER_DOC)),
        PageIx(id.rem_euclid(PAGES_PER_DOC) as u32),
    )
}

/// FTS5 trong `text.db`. Lệnh ghi cần kết nối ghi; lệnh tìm theo project hoặc mọi project cần kết nối đọc
/// có `zbook.db` gắn dưới tên `u`.
pub struct Fts5<'c>(pub &'c Connection);

impl Scope {
    /// Điều kiện lọc; `?2` là tham số của phạm vi (0 khi không dùng).
    fn filter(self) -> (&'static str, i64) {
        match self {
            // Khoảng rowid được FTS5 đẩy xuống chỉ mục, nhanh hơn lọc sau.
            Self::Doc(d) => (
                "rowid BETWEEN ?2 * 100000 AND ?2 * 100000 + 99999",
                d.0,
            ),
            Self::Project(p) => (
                "rowid / 100000 IN (SELECT doc_id FROM u.project_doc
                                    WHERE project_id = ?2 AND removed_at IS NULL)",
                p.0,
            ),
            Self::All => (
                "rowid / 100000 IN (SELECT pd.doc_id FROM u.project_doc pd
                                    JOIN u.project p ON p.id = pd.project_id
                                    WHERE pd.removed_at IS NULL AND p.removed_at IS NULL) AND ?2 = 0",
                0,
            ),
        }
    }
}

const _: () = assert!(
    PAGES_PER_DOC == 100_000,
    "các câu SQL ở đây viết thẳng 100000"
);

fn expression(query: &Query, how: Match, col: Column) -> Option<String> {
    match how {
        Match::Phrase => query.phrase_match(col),
        Match::AllTerms => query.all_terms_match(col),
    }
}

impl TextIndex for Fts5<'_> {
    fn put(&self, doc: DocId, page: PageIx, text: &str) -> Result<()> {
        put_row(self.0, "page_fts", page_id(doc, page), text)
    }

    fn remove(&self, doc: DocId, page: PageIx) -> Result<()> {
        remove_row(self.0, "page_fts", page_id(doc, page))
    }

    fn first(&self, query: &Query, scope: Scope, limit: usize) -> Result<Vec<PageHit>> {
        let (filter, arg) = scope.filter();
        let sql =
            format!("SELECT rowid FROM page_fts WHERE page_fts MATCH ?1 AND {filter} LIMIT ?3");
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for &col in query.columns() {
            let Some(expr) = query.phrase_match(col) else {
                continue;
            };
            let ids = all(self.0, &sql, (expr, arg, limit as i64), |r| {
                r.get::<_, i64>(0)
            })?;
            for id in ids {
                if out.len() == limit {
                    return Ok(out);
                }
                if seen.insert(id) {
                    let (doc, page) = split_page_id(id);
                    out.push(PageHit {
                        doc,
                        page,
                        accent_exact: col == Column::Body,
                    });
                }
            }
        }
        Ok(out)
    }

    fn scored(&self, query: &Query, scope: Scope, how: Match) -> Result<Vec<Scored>> {
        let (filter, arg) = scope.filter();
        let sql = format!("SELECT rowid, rank FROM page_fts WHERE page_fts MATCH ?1 AND {filter}");
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for &col in query.columns() {
            let Some(expr) = expression(query, how, col) else {
                continue;
            };
            let mut stmt = self.0.prepare_cached(&sql)?;
            let mut rows = stmt.query((expr, arg))?;
            while let Some(r) = rows.next()? {
                let id: i64 = r.get(0)?;
                if seen.insert(id) {
                    let (doc, page) = split_page_id(id);
                    out.push(Scored {
                        hit: PageHit {
                            doc,
                            page,
                            accent_exact: col == Column::Body,
                        },
                        score: r.get(1)?,
                    });
                }
            }
        }
        Ok(out)
    }
}

/// Bảng không chứa nội dung (contentless) không có UPSERT: xóa rồi chèn.
pub(crate) fn put_row(conn: &Connection, table: &str, rowid: i64, text: &str) -> Result<()> {
    remove_row(conn, table, rowid)?;
    let body = normalize_str(text, Form::Body);
    let fold = normalize_str(text, Form::Fold);
    exec(
        conn,
        &format!("INSERT INTO {table}(rowid, body, fold) VALUES(?1, ?2, ?3)"),
        (rowid, body, fold),
    )?;
    Ok(())
}

pub(crate) fn remove_row(conn: &Connection, table: &str, rowid: i64) -> Result<()> {
    exec(
        conn,
        &format!("DELETE FROM {table} WHERE rowid = ?1"),
        [rowid],
    )?;
    Ok(())
}

// --- Dựng lại chỉ mục từ `page.text`, `note_text.text` ---

/// Con trỏ dựng lại, cất trong `meta` để tắt app giữa chừng thì lần sau làm tiếp. Có khóa này nghĩa là chưa xong.
const REBUILD_KEY: &str = "fts_rebuild_after";

/// Làm rỗng cả hai bảng FTS và đặt con trỏ về đầu. Sau đó gọi [`rebuild_step`] tới khi hết.
///
/// Lệnh `rebuild` của FTS5 không dùng được với bảng không chứa nội dung (07 mục 12.1).
pub fn start_rebuild(conn: &Connection) -> Result<()> {
    crate::util::atomic(conn, || {
        for (table, ddl) in [
            ("page_fts", crate::schema::FTS_PAGE_DDL),
            ("note_fts", crate::schema::FTS_NOTE_DDL),
        ] {
            let emptied = crate::util::atomic(conn, || {
                conn.execute(
                    &format!("INSERT INTO {table}({table}) VALUES('delete-all')"),
                    [],
                )?;
                Ok(())
            });
            if emptied.is_err() {
                // Bảng bóng hỏng nặng tới mức không làm rỗng được: bỏ cả bảng.
                conn.execute_batch(&format!("DROP TABLE IF EXISTS {table}; {ddl};"))?;
            }
        }
        exec(
            conn,
            "INSERT INTO main.meta(key, value) VALUES(?1, '-1')
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [REBUILD_KEY],
        )?;
        for (id, text) in all(conn, "SELECT note_id, text FROM note_text", [], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })? {
            put_row(conn, "note_fts", id, &text)?;
        }
        Ok(())
    })
}

pub fn rebuild_pending(conn: &Connection) -> Result<bool> {
    Ok(first(
        conn,
        "SELECT 1 FROM main.meta WHERE key = ?1",
        [REBUILD_KEY],
        |_| Ok(()),
    )?
    .is_some())
}

/// Dựng lại tối đa `pages` trang kế tiếp. `true` khi còn việc.
pub fn rebuild_step(conn: &Connection, pages: usize) -> Result<bool> {
    crate::util::atomic(conn, || {
        let after: Option<String> = first(
            conn,
            "SELECT value FROM main.meta WHERE key = ?1",
            [REBUILD_KEY],
            |r| r.get(0),
        )?;
        let Some(after) = after else {
            return Ok(false);
        };
        let after: i64 = after.parse().unwrap_or(-1);
        let batch = all(
            conn,
            "SELECT page_id, text FROM page
             WHERE page_id > ?1 AND text IS NOT NULL ORDER BY page_id LIMIT ?2",
            (after, pages as i64),
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )?;
        for (id, text) in &batch {
            put_row(conn, "page_fts", *id, text)?;
        }
        match batch.last() {
            Some((last, _)) => {
                exec(
                    conn,
                    "UPDATE main.meta SET value = ?2 WHERE key = ?1",
                    (REBUILD_KEY, last.to_string()),
                )?;
                Ok(true)
            }
            None => {
                exec(conn, "DELETE FROM main.meta WHERE key = ?1", [REBUILD_KEY])?;
                Ok(false)
            }
        }
    })
}
