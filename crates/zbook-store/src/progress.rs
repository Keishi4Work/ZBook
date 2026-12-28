//! Tiến độ đọc và vị trí đọc (05 mục 4.6, 07 mục 7.4). Theo PDF, không theo project: đọc ở đâu cũng tính.

use crate::error::Result;
use crate::page::text_enum;
use crate::util::{all, atomic, exec, first};
use rusqlite::{Connection, Row};
use zbook_core::{DocId, PageIx, ProjectId};

text_enum!(
    /// Vì sao một trang được tính là đã đọc.
    ReadSource {
        /// Xem đủ lâu.
        Auto = "auto",
        /// Người dùng tự đánh dấu.
        Manual = "manual",
        /// Có highlight hoặc trích dẫn.
        Mark = "mark",
        /// Đã diễn đạt.
        Learned = "learned",
        /// Đã nghe đọc trong app.
        Audio = "audio",
    }
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageRead {
    pub page: PageIx,
    pub dwell_ms: u64,
    pub read: bool,
    pub source: Option<ReadSource>,
    /// Không tính vào tiến độ (bìa, phụ lục).
    pub skipped: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Trang đã đọc, không kể trang bỏ qua.
    pub read: u32,
    /// Tổng số trang trừ trang bỏ qua; 0 khi chưa biết số trang.
    pub total: u32,
}

/// Vị trí đọc gần nhất.
#[derive(Clone, Debug, PartialEq)]
pub struct DocView {
    pub page: PageIx,
    /// Phần của trang nằm phía trên mép khung nhìn; âm khi trang bắt đầu bên dưới mép đó.
    pub y_frac: f64,
    pub zoom: f64,
    /// Kiểu vừa khung, do lớp giao diện đặt.
    pub fit: String,
}

/// Cộng thời gian xem. Không tự quyết định trang đã đọc: việc đó của `ReadTracker`.
pub fn add_dwell(conn: &Connection, doc: DocId, page: PageIx, add_ms: u64, now: i64) -> Result<()> {
    exec(
        conn,
        "INSERT INTO page_read(doc_id, page, dwell_ms, updated_at) VALUES(?1, ?2, ?3, ?4)
         ON CONFLICT(doc_id, page) DO UPDATE SET dwell_ms = dwell_ms + excluded.dwell_ms,
           updated_at = excluded.updated_at",
        (doc.0, page.0, add_ms as i64, now),
    )?;
    Ok(())
}

/// Đánh dấu đã đọc. Trang đã đọc rồi thì giữ lý do đầu tiên.
pub fn mark_read(
    conn: &Connection,
    doc: DocId,
    pages: impl IntoIterator<Item = PageIx>,
    source: ReadSource,
    now: i64,
) -> Result<()> {
    atomic(conn, || {
        for page in pages {
            exec(
                conn,
                "INSERT INTO page_read(doc_id, page, is_read, source, updated_at) VALUES(?1, ?2, 1, ?3, ?4)
                 ON CONFLICT(doc_id, page) DO UPDATE SET is_read = 1, source = excluded.source,
                   updated_at = excluded.updated_at
                 WHERE is_read = 0",
                (doc.0, page.0, source.as_str(), now),
            )?;
        }
        Ok(())
    })
}

/// Đánh dấu tay "chưa đọc": thời gian xem về 0, nên chỉ thành đã đọc lại sau một lần xem mới đủ lâu.
pub fn mark_unread(
    conn: &Connection,
    doc: DocId,
    pages: impl IntoIterator<Item = PageIx>,
    now: i64,
) -> Result<()> {
    atomic(conn, || {
        for page in pages {
            exec(
                conn,
                "INSERT INTO page_read(doc_id, page, source, updated_at) VALUES(?1, ?2, 'manual', ?3)
                 ON CONFLICT(doc_id, page) DO UPDATE SET is_read = 0, dwell_ms = 0, source = 'manual',
                   updated_at = excluded.updated_at",
                (doc.0, page.0, now),
            )?;
        }
        Ok(())
    })
}

/// Bỏ qua hoặc tính lại các trang vào tiến độ. Không đổi việc đã đọc hay chưa.
pub fn set_skipped(
    conn: &Connection,
    doc: DocId,
    pages: impl IntoIterator<Item = PageIx>,
    skipped: bool,
    now: i64,
) -> Result<()> {
    atomic(conn, || {
        for page in pages {
            exec(
                conn,
                "INSERT INTO page_read(doc_id, page, skipped, updated_at) VALUES(?1, ?2, ?3, ?4)
                 ON CONFLICT(doc_id, page) DO UPDATE SET skipped = excluded.skipped,
                   updated_at = excluded.updated_at",
                (doc.0, page.0, skipped, now),
            )?;
        }
        Ok(())
    })
}

/// Các trang có ghi nhận, theo thứ tự. Trang vắng mặt là chưa xem lần nào.
pub fn pages(conn: &Connection, doc: DocId) -> Result<Vec<PageRead>> {
    all(
        conn,
        "SELECT page, dwell_ms, is_read, source, skipped FROM page_read WHERE doc_id = ?1 ORDER BY page",
        [doc.0],
        |r| {
            Ok(PageRead {
                page: PageIx(r.get(0)?),
                dwell_ms: r.get::<_, i64>(1)?.max(0) as u64,
                read: r.get(2)?,
                source: r
                    .get_ref(3)?
                    .as_str_or_null()?
                    .map(ReadSource::from_db)
                    .transpose()?,
                skipped: r.get(4)?,
            })
        },
    )
}

/// Điều kiện `page < page_count` bỏ qua dòng thừa khi file thay bằng bản ngắn hơn.
const PROGRESS: &str = "coalesce(d.page_count, 0)
       - (SELECT count(*) FROM page_read r WHERE r.doc_id = d.id AND r.skipped AND r.page < d.page_count),
     (SELECT count(*) FROM page_read r WHERE r.doc_id = d.id AND r.is_read AND NOT r.skipped
        AND r.page < d.page_count)";

fn progress_row(r: &Row<'_>, at: usize) -> rusqlite::Result<Progress> {
    Ok(Progress {
        total: r.get(at)?,
        read: r.get(at + 1)?,
    })
}

pub fn of_doc(conn: &Connection, doc: DocId) -> Result<Progress> {
    Ok(first(
        conn,
        &format!("SELECT {PROGRESS} FROM doc d WHERE d.id = ?1"),
        [doc.0],
        |r| progress_row(r, 0),
    )?
    .unwrap_or_default())
}

/// Tiến độ từng PDF của project. Tổng của project là tổng hai cột, để file dài không bị tính ngang file ngắn.
pub fn of_project(conn: &Connection, project: ProjectId) -> Result<Vec<(DocId, Progress)>> {
    all(
        conn,
        &format!(
            "SELECT d.id, {PROGRESS} FROM project_doc pd JOIN doc d ON d.id = pd.doc_id
             WHERE pd.project_id = ?1 AND pd.removed_at IS NULL ORDER BY pd.sort_key, d.id"
        ),
        [project.0],
        |r| Ok((DocId(r.get(0)?), progress_row(r, 1)?)),
    )
}

impl std::iter::Sum for Progress {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::default(), |a, b| Self {
            read: a.read + b.read,
            total: a.total + b.total,
        })
    }
}

pub fn save_view(conn: &Connection, doc: DocId, v: &DocView, now: i64) -> Result<()> {
    exec(
        conn,
        "INSERT INTO doc_view(doc_id, page, y_frac, zoom, fit, updated_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(doc_id) DO UPDATE SET page = excluded.page, y_frac = excluded.y_frac,
           zoom = excluded.zoom, fit = excluded.fit, updated_at = excluded.updated_at",
        (doc.0, v.page.0, v.y_frac, v.zoom, &v.fit, now),
    )?;
    Ok(())
}

pub fn view(conn: &Connection, doc: DocId) -> Result<Option<DocView>> {
    first(
        conn,
        "SELECT page, y_frac, zoom, fit FROM doc_view WHERE doc_id = ?1",
        [doc.0],
        |r| view_row(r, 0),
    )
}

/// Lần xem PDF này gần nhất, mili giây Unix.
pub fn viewed_at(conn: &Connection, doc: DocId) -> Result<Option<i64>> {
    first(
        conn,
        "SELECT updated_at FROM doc_view WHERE doc_id = ?1",
        [doc.0],
        |r| r.get(0),
    )
}

fn view_row(r: &Row<'_>, at: usize) -> rusqlite::Result<DocView> {
    Ok(DocView {
        page: PageIx(r.get(at)?),
        y_frac: r.get(at + 1)?,
        zoom: r.get(at + 2)?,
        fit: r.get(at + 3)?,
    })
}

/// "Đọc tiếp": PDF xem gần nhất trong project và vị trí của nó.
pub fn resume(conn: &Connection, project: ProjectId) -> Result<Option<(DocId, DocView)>> {
    first(
        conn,
        "SELECT v.doc_id, v.page, v.y_frac, v.zoom, v.fit
         FROM doc_view v JOIN project_doc pd ON pd.doc_id = v.doc_id
         WHERE pd.project_id = ?1 AND pd.removed_at IS NULL ORDER BY v.updated_at DESC LIMIT 1",
        [project.0],
        |r| Ok((DocId(r.get(0)?), view_row(r, 1)?)),
    )
}
