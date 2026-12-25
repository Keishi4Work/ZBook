//! Trang trong `text.db`: chữ, tọa độ, trạng thái, hàng đợi (07 mục 3.3, 3.4, 5.4).
//!
//! Hàm ghi chạy trên kết nối `db-text`. Hàm đọc nào cần biết project hay trạng thái PDF thì ghi rõ "kết nối đọc".

use crate::error::{Error, Result};
use crate::geom::{self, CharBox};
use crate::index::{Fts5, TextIndex, page_id, split_page_id};
use crate::util::{all, atomic, exec, first};
use rusqlite::{Connection, Row};
use zbook_core::anchor::{PageText, PageTexts};
use zbook_core::text::normalize::{Form, normalize_str, tokens};
use zbook_core::text::quality::Lang;
use zbook_core::tuning::{PAGE_MAX_TRIES, PAGES_PER_DOC};
use zbook_core::{DocHash, DocId, PageIx, ProjectId};

macro_rules! text_enum {
    ($(#[$doc:meta])* $name:ident { $($(#[$vdoc:meta])* $var:ident = $s:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($(#[$vdoc])* $var),+ }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$var => $s),+ }
            }

            pub(crate) fn from_db(s: &str) -> rusqlite::Result<Self> {
                match s {
                    $($s => Ok(Self::$var),)+
                    _ => Err(rusqlite::Error::InvalidQuery),
                }
            }
        }
    };
}
pub(crate) use text_enum;

text_enum!(
    /// `page.state`. Hàng đợi chính là cột này: không có bảng hàng đợi riêng.
    PageState {
        /// Chờ trích chữ.
        Pending = "pending",
        NeedOcr = "need_ocr",
        Ready = "ready",
        Failed = "failed",
    }
);

text_enum!(TextSource {
    Native = "native",
    Ocr = "ocr",
});

text_enum!(OcrReason {
    NoText = "no_text",
    BrokenText = "broken_text",
});

/// Kết quả của một trang, từ lớp chữ sẵn hoặc OCR.
#[derive(Clone, Debug)]
pub struct PageContent {
    pub doc: DocId,
    pub page: PageIx,
    pub source: TextSource,
    /// NFC, `\n` cuối dòng.
    pub text: String,
    /// Một hộp cho mỗi ký tự Unicode của `text`.
    pub geom: Vec<CharBox>,
    /// 0 đến 1; `None` khi không chấm.
    pub quality: Option<f32>,
}

/// Ghi kích thước mọi trang sau khi worker mở được file. Trang đã có thì giữ nguyên chữ và trạng thái, nên gọi
/// lại bao nhiêu lần cũng không phải làm lại trang đã xong (N7).
pub fn begin_doc(
    conn: &Connection,
    doc: DocId,
    hash: &DocHash,
    sizes: &[(f32, f32)],
) -> Result<()> {
    if sizes.len() as i64 > PAGES_PER_DOC {
        return Err(Error::Invalid(format!("PDF có {} trang", sizes.len())));
    }
    atomic(conn, || {
        // Số `doc_id` hay hash đang thuộc về cuốn khác: chữ cũ là của cuốn khác, bỏ hẳn.
        for old in all(
            conn,
            "SELECT doc_id FROM doc_ref WHERE (doc_id = ?1) <> (hash = ?2)",
            (doc.0, hash.0),
            |r| r.get(0).map(DocId),
        )? {
            drop_doc(conn, old)?;
        }
        exec(
            conn,
            "INSERT INTO doc_ref(doc_id, hash) VALUES(?1, ?2) ON CONFLICT(doc_id) DO NOTHING",
            (doc.0, hash.0),
        )?;
        for id in all(
            conn,
            "SELECT page_id FROM page WHERE doc_id = ?1 AND page >= ?2",
            (doc.0, sizes.len() as i64),
            |r| r.get::<_, i64>(0),
        )? {
            let (d, p) = split_page_id(id);
            Fts5(conn).remove(d, p)?;
            exec(conn, "DELETE FROM page WHERE page_id = ?1", [id])?;
        }
        for (i, (w, h)) in sizes.iter().enumerate() {
            let page = PageIx(i as u32);
            exec(
                conn,
                "INSERT INTO page(page_id, doc_id, page, width, height, state)
                 VALUES(?1, ?2, ?3, ?4, ?5, 'pending')
                 ON CONFLICT(page_id) DO UPDATE SET width = excluded.width, height = excluded.height",
                (page_id(doc, page), doc.0, page.0, w, h),
            )?;
        }
        Ok(())
    })
}

/// Ghi chữ, tọa độ, chỉ mục và trạng thái `ready` của một trang, tất cả hoặc không gì cả.
///
/// `text_rev` tăng khi chữ khác lần trước, để neo cũ biết phải tìm lại.
pub fn write_ready(conn: &Connection, c: &PageContent) -> Result<()> {
    let chars = c.text.chars().count();
    if c.geom.len() != chars {
        return Err(Error::Invalid(format!(
            "trang có {chars} ký tự nhưng {} hộp",
            c.geom.len()
        )));
    }
    let geom = geom::encode(&c.geom)?;
    let words = tokens(&normalize_str(&c.text, Form::Body)).len() as i64;
    atomic(conn, || {
        let n = exec(
            conn,
            "UPDATE page SET state = 'ready', source = ?2, quality = ?3, geom = ?5, word_count = ?6,
               text_rev = text_rev + (text IS NOT NULL AND text <> ?4), text = ?4,
               tries = 0, error = NULL
             WHERE page_id = ?1",
            (
                page_id(c.doc, c.page),
                c.source.as_str(),
                c.quality,
                &c.text,
                geom,
                words,
            ),
        )?;
        if n == 0 {
            return Err(Error::NotFound("trang"));
        }
        Fts5(conn).put(c.doc, c.page, &c.text)
    })
}

/// Đưa trang vào hàng OCR, cả khi người dùng yêu cầu nhận dạng lại. Chữ cũ còn đó tới khi có chữ mới.
pub fn need_ocr(conn: &Connection, doc: DocId, page: PageIx, reason: OcrReason) -> Result<()> {
    let n = exec(
        conn,
        "UPDATE page SET state = 'need_ocr', ocr_reason = ?2, tries = 0, error = NULL WHERE page_id = ?1",
        (page_id(doc, page), reason.as_str()),
    )?;
    found(n, "trang")
}

/// Worker chết, quá giờ hoặc báo lỗi ở trang này. Trang ở lại hàng đợi cho tới lần thứ `PAGE_MAX_TRIES`.
pub fn record_failure(
    conn: &Connection,
    doc: DocId,
    page: PageIx,
    error: &str,
) -> Result<PageState> {
    first(
        conn,
        "UPDATE page SET tries = tries + 1, error = ?2,
           state = CASE WHEN tries + 1 >= ?3 THEN 'failed' ELSE state END
         WHERE page_id = ?1 RETURNING state",
        (page_id(doc, page), error, PAGE_MAX_TRIES),
        |r| PageState::from_db(r.get_ref(0)?.as_str()?),
    )?
    .ok_or(Error::NotFound("trang"))
}

/// Trang lỗi của một file và lý do, theo thứ tự trang.
pub fn failed(conn: &Connection, doc: DocId) -> Result<Vec<(PageIx, String)>> {
    all(
        conn,
        "SELECT page, coalesce(error, '') FROM page WHERE doc_id = ?1 AND state = 'failed' ORDER BY page",
        [doc.0],
        |r| Ok((PageIx(r.get(0)?), r.get(1)?)),
    )
}

/// "Thử lại" cho trang lỗi (`None`: mọi trang lỗi của file). Trả về số trang vào lại hàng đợi.
pub fn retry_failed(conn: &Connection, doc: DocId, page: Option<PageIx>) -> Result<usize> {
    exec(
        conn,
        "UPDATE page SET tries = 0, error = NULL,
           state = CASE WHEN ocr_reason IS NULL THEN 'pending' ELSE 'need_ocr' END
         WHERE doc_id = ?1 AND state = 'failed' AND (?2 IS NULL OR page = ?2)",
        (doc.0, page.map(|p| p.0)),
    )
}

/// Xóa mọi thứ về một PDF khỏi `text.db`. Không đụng `zbook.db`.
pub fn drop_doc(conn: &Connection, doc: DocId) -> Result<()> {
    atomic(conn, || {
        remove_fts_of(conn, doc)?;
        exec(conn, "DELETE FROM page WHERE doc_id = ?1", [doc.0])?;
        exec(conn, "DELETE FROM doc_ref WHERE doc_id = ?1", [doc.0])?;
        Ok(())
    })
}

pub(crate) fn remove_fts_of(conn: &Connection, doc: DocId) -> Result<()> {
    exec(
        conn,
        "DELETE FROM page_fts WHERE rowid IN (SELECT page_id FROM page WHERE doc_id = ?1)",
        [doc.0],
    )?;
    Ok(())
}

pub fn set_outline(conn: &Connection, doc: DocId, outline_json: Option<&str>) -> Result<()> {
    let n = exec(
        conn,
        "UPDATE doc_ref SET outline_json = ?2 WHERE doc_id = ?1",
        (doc.0, outline_json),
    )?;
    found(n, "PDF")
}

pub fn outline(conn: &Connection, doc: DocId) -> Result<Option<String>> {
    Ok(first(
        conn,
        "SELECT outline_json FROM doc_ref WHERE doc_id = ?1",
        [doc.0],
        |r| r.get(0),
    )?
    .flatten())
}

pub fn set_lang(conn: &Connection, doc: DocId, lang: Option<Lang>) -> Result<()> {
    let s = lang.map(|l| match l {
        Lang::Vi => "vi",
        Lang::En => "en",
        Lang::Mixed => "mixed",
    });
    let n = exec(
        conn,
        "UPDATE doc_ref SET lang = ?2 WHERE doc_id = ?1",
        (doc.0, s),
    )?;
    found(n, "PDF")
}

pub fn lang(conn: &Connection, doc: DocId) -> Result<Option<Lang>> {
    Ok(first(
        conn,
        "SELECT lang FROM doc_ref WHERE doc_id = ?1",
        [doc.0],
        |r| r.get::<_, Option<String>>(0),
    )?
    .flatten()
    .and_then(|s| match s.as_str() {
        "vi" => Some(Lang::Vi),
        "en" => Some(Lang::En),
        "mixed" => Some(Lang::Mixed),
        _ => None,
    }))
}

fn found(changed: usize, what: &'static str) -> Result<()> {
    if changed == 0 {
        Err(Error::NotFound(what))
    } else {
        Ok(())
    }
}

// --- Đọc ---

/// Mọi điều về một trang trừ chữ và tọa độ.
#[derive(Clone, Debug, PartialEq)]
pub struct PageInfo {
    pub page: PageIx,
    /// Point, sau khi xoay.
    pub width: f32,
    pub height: f32,
    pub state: PageState,
    pub source: Option<TextSource>,
    /// Vì sao phải OCR; còn đó cả sau khi OCR xong.
    pub ocr_reason: Option<OcrReason>,
    pub quality: Option<f32>,
    pub word_count: Option<u32>,
    pub error: Option<String>,
    /// Số lần đã làm hỏng ở trạng thái hiện tại.
    pub tries: u32,
}

fn page_info(r: &Row<'_>) -> rusqlite::Result<PageInfo> {
    Ok(PageInfo {
        page: PageIx(r.get(0)?),
        width: r.get(1)?,
        height: r.get(2)?,
        state: PageState::from_db(r.get_ref(3)?.as_str()?)?,
        source: r
            .get_ref(4)?
            .as_str_or_null()?
            .map(TextSource::from_db)
            .transpose()?,
        ocr_reason: r
            .get_ref(5)?
            .as_str_or_null()?
            .map(OcrReason::from_db)
            .transpose()?,
        quality: r.get(6)?,
        word_count: r.get(7)?,
        error: r.get(8)?,
        tries: r.get(9)?,
    })
}

/// Các trang của một PDF, theo thứ tự.
pub fn list(conn: &Connection, doc: DocId) -> Result<Vec<PageInfo>> {
    all(
        conn,
        "SELECT page, width, height, state, source, ocr_reason, quality, word_count, error, tries
         FROM page WHERE doc_id = ?1 ORDER BY page",
        [doc.0],
        page_info,
    )
}

pub fn info(conn: &Connection, doc: DocId, page: PageIx) -> Result<Option<PageInfo>> {
    first(
        conn,
        "SELECT page, width, height, state, source, ocr_reason, quality, word_count, error, tries
         FROM page WHERE page_id = ?1",
        [page_id(doc, page)],
        page_info,
    )
}

/// Chữ của trang; `None` khi chưa có.
pub fn text(conn: &Connection, doc: DocId, page: PageIx) -> Result<Option<PageText>> {
    Ok(first(
        conn,
        "SELECT text, text_rev FROM page WHERE page_id = ?1",
        [page_id(doc, page)],
        |r| {
            Ok(r.get::<_, Option<String>>(0)?.map(|text| PageText {
                text,
                text_rev: r.get(1).unwrap_or(1),
            }))
        },
    )?
    .flatten())
}

/// Chữ và hộp từng ký tự, để chọn chữ và tô sáng. Đọc cùng một lần để hai thứ luôn khớp nhau.
pub fn text_and_geom(
    conn: &Connection,
    doc: DocId,
    page: PageIx,
) -> Result<Option<(PageText, Vec<CharBox>)>> {
    let row = first(
        conn,
        "SELECT text, text_rev, geom FROM page WHERE page_id = ?1 AND text IS NOT NULL AND geom IS NOT NULL",
        [page_id(doc, page)],
        |r| {
            Ok((
                PageText {
                    text: r.get(0)?,
                    text_rev: r.get(1)?,
                },
                r.get::<_, Vec<u8>>(2)?,
            ))
        },
    )?;
    row.map(|(t, blob)| {
        let boxes = geom::decode(&blob, t.text.chars().count())?;
        Ok((t, boxes))
    })
    .transpose()
}

/// Nơi `zbook_core::anchor::resolve` đọc chữ. Lỗi đọc được coi như trang chưa có chữ.
pub struct DocTexts<'c> {
    conn: &'c Connection,
    doc: DocId,
    page_count: u32,
}

impl<'c> DocTexts<'c> {
    pub fn new(conn: &'c Connection, doc: DocId) -> Result<Self> {
        let page_count = first(
            conn,
            "SELECT count(*) FROM page WHERE doc_id = ?1",
            [doc.0],
            |r| r.get(0),
        )?
        .unwrap_or(0);
        Ok(Self {
            conn,
            doc,
            page_count,
        })
    }
}

impl PageTexts for DocTexts<'_> {
    fn page_text(&self, page: PageIx) -> Option<PageText> {
        text(self.conn, self.doc, page).ok().flatten()
    }

    fn page_count(&self) -> u32 {
        self.page_count
    }
}

// --- Hàng đợi ---

/// PDF và khóa thứ tự của nó: theo project, rồi theo thứ tự người dùng kéo xếp. Chỉ PDF chưa bị gỡ.
const LIVE_DOCS: &str = "SELECT pd.doc_id AS id, min(p.sort_key || ' ' || pd.sort_key) AS k
     FROM u.project_doc pd JOIN u.project p ON p.id = pd.project_id
     WHERE pd.removed_at IS NULL AND p.removed_at IS NULL GROUP BY pd.doc_id";

/// Các trang ở `state`, theo thứ tự project, file, trang. Kết nối đọc.
///
/// Với `Pending` là hàng trích chữ, với `NeedOcr` là hàng OCR. File đang khóa hoặc hỏng thì không nằm trong đây.
pub fn queue(conn: &Connection, state: PageState) -> Result<Vec<(DocId, PageIx)>> {
    all(
        conn,
        &format!(
            "SELECT pg.doc_id, pg.page FROM ({LIVE_DOCS}) o
             JOIN u.doc d ON d.id = o.id AND d.state = 'ok'
             JOIN page pg ON pg.doc_id = o.id AND pg.state = ?1
             ORDER BY o.k, pg.doc_id, pg.page"
        ),
        [state.as_str()],
        |r| Ok((DocId(r.get(0)?), PageIx(r.get(1)?))),
    )
}

/// PDF mà worker phải mở (lại): chưa kiểm tra, hoặc số dòng `page` khác `page_count`. Kết nối đọc.
pub fn docs_to_open(conn: &Connection) -> Result<Vec<DocId>> {
    all(
        conn,
        &format!(
            "SELECT o.id FROM ({LIVE_DOCS}) o JOIN u.doc d ON d.id = o.id
             WHERE d.state = 'checking' OR (d.state = 'ok' AND d.page_count IS NOT
                   (SELECT count(*) FROM page WHERE page.doc_id = o.id))
             ORDER BY o.k, o.id"
        ),
        [],
        |r| r.get(0).map(DocId),
    )
}

// --- Trạng thái hiển thị ---

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageCounts {
    pub pending: u32,
    pub need_ocr: u32,
    pub ready: u32,
    pub failed: u32,
    /// Trang đã có chữ nhờ OCR, nằm trong `ready`. Chỉ đếm khi còn trang chờ OCR.
    pub ocr_done: u32,
}

/// Trạng thái chữ của một PDF, suy ra từ đếm (07 mục 5.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextStatus {
    Checking,
    /// "Đang OCR `done`/`total`", chỉ tính trang phải OCR.
    Ocr {
        done: u32,
        total: u32,
    },
    Ready,
    ReadyWithErrors(u32),
}

impl PageCounts {
    pub fn total(&self) -> u32 {
        self.pending + self.need_ocr + self.ready + self.failed
    }

    pub fn status(&self) -> TextStatus {
        if self.total() == 0 || self.pending > 0 {
            TextStatus::Checking
        } else if self.need_ocr > 0 {
            TextStatus::Ocr {
                done: self.ocr_done,
                total: self.ocr_done + self.need_ocr,
            }
        } else if self.failed > 0 {
            TextStatus::ReadyWithErrors(self.failed)
        } else {
            TextStatus::Ready
        }
    }
}

pub fn counts(conn: &Connection, doc: DocId) -> Result<PageCounts> {
    Ok(tally(conn, "SELECT ?1", doc.0)?
        .pop()
        .map_or_else(PageCounts::default, |(_, c)| c))
}

/// Đếm theo từng PDF của project. PDF chưa có dòng `page` nào thì vắng mặt. Kết nối đọc.
pub fn counts_in_project(
    conn: &Connection,
    project: ProjectId,
) -> Result<Vec<(DocId, PageCounts)>> {
    tally(
        conn,
        "SELECT doc_id FROM u.project_doc WHERE project_id = ?1 AND removed_at IS NULL",
        project.0,
    )
}

/// Đếm chỉ trên chỉ mục `page_todo`: mỗi dòng `page` chiếm gần trọn một trang đĩa, đọc bảng để đếm tốn gấp
/// nhiều lần. Riêng `ocr_done` phải đọc bảng, nên chỉ hỏi cho file còn đang OCR.
fn tally(conn: &Connection, docs: &str, param: i64) -> Result<Vec<(DocId, PageCounts)>> {
    let rows = all(
        conn,
        &format!(
            "SELECT doc_id, state, count(*) FROM page INDEXED BY page_todo
             WHERE state IN ('pending', 'need_ocr', 'ready', 'failed') AND doc_id IN ({docs})
             GROUP BY doc_id, state ORDER BY doc_id"
        ),
        [param],
        |r| {
            Ok((
                DocId(r.get(0)?),
                PageState::from_db(r.get_ref(1)?.as_str()?)?,
                r.get::<_, u32>(2)?,
            ))
        },
    )?;
    let mut out: Vec<(DocId, PageCounts)> = Vec::new();
    for (doc, state, n) in rows {
        if out.last().is_none_or(|(d, _)| *d != doc) {
            out.push((doc, PageCounts::default()));
        }
        if let Some((_, c)) = out.last_mut() {
            match state {
                PageState::Pending => c.pending = n,
                PageState::NeedOcr => c.need_ocr = n,
                PageState::Ready => c.ready = n,
                PageState::Failed => c.failed = n,
            }
        }
    }
    for (doc, c) in out.iter_mut().filter(|(_, c)| c.need_ocr > 0) {
        c.ocr_done = first(
            conn,
            "SELECT count(*) FROM page WHERE doc_id = ?1 AND state = 'ready' AND source = 'ocr'",
            [doc.0],
            |r| r.get(0),
        )?
        .unwrap_or(0);
    }
    Ok(out)
}
