//! Cổng ra của crate: ghi kho và báo tiến độ.

use serde::{Deserialize, Serialize};
use zbook_core::text::quality::Lang;
use zbook_core::{DocId, PageIx};
use zbook_pdf::{CharBox, OutlineItem, PageSize};

use crate::protocol::OpenProblem;

/// Khớp `page.state` (07 mục 3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageState {
    Pending,
    NeedOcr,
    Ready,
    Failed,
}

/// Khớp `page.source`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSource {
    Native,
    Ocr,
}

/// Khớp `page.ocr_reason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OcrReason {
    NoText,
    BrokenText,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageContent {
    pub source: TextSource,
    /// NFC, `\n` cuối dòng. Rỗng khi trang không có chữ.
    pub text: String,
    /// Một hộp cho mỗi ký tự Unicode của `text`.
    pub geom: Vec<CharBox>,
    /// 0 đến 1, chỉ có ở trang OCR có chữ.
    pub quality: Option<f32>,
}

/// Không ghi được kho, ví dụ hết đĩa. Chuỗi là để ghi log.
#[derive(Clone, Debug, thiserror::Error)]
#[error("không ghi được kết quả: {0}")]
pub struct SinkError(pub String);

pub type SinkResult = Result<(), SinkError>;

/// Nơi nhận kết quả. Các hàm được gọi lần lượt trên luồng `ingest`.
///
/// Trả lỗi thì việc nhập dừng lại, trang đó coi như chưa làm; [`crate::Ingest::resume`] để thử lại. Vì vậy mỗi hàm
/// phải ghi trọn hoặc không ghi gì, và gọi lại với cùng dữ liệu phải ra cùng kết quả.
pub trait IngestSink: Send {
    /// Mở được file. Trang đã có trong kho phải giữ nguyên chữ và trạng thái (N7).
    fn opened(&mut self, doc: DocId, pages: &[PageSize]) -> SinkResult;
    fn outline(&mut self, doc: DocId, items: &[OutlineItem]) -> SinkResult;
    /// Không mở được: cần mật khẩu, hỏng, không thấy file.
    fn problem(&mut self, doc: DocId, problem: &OpenProblem) -> SinkResult;
    /// Chữ, tọa độ, chỉ mục và `ready`, trong một giao dịch.
    fn page_ready(&mut self, doc: DocId, page: PageIx, content: PageContent) -> SinkResult;
    fn page_needs_ocr(&mut self, doc: DocId, page: PageIx, reason: OcrReason) -> SinkResult;
    /// Một lần làm hỏng: tăng `tries`. `gave_up`: đã đủ số lần, trang thành `failed`.
    fn page_attempt_failed(
        &mut self,
        doc: DocId,
        page: PageIx,
        error: &str,
        gave_up: bool,
    ) -> SinkResult;
    /// Worker chết trong PDFium ở trang này: cộng một lần vào `doc.crash_pages`.
    fn page_crashed(&mut self, doc: DocId, page: PageIx) -> SinkResult;
    /// Trích chữ xong cả file và đoán được ngôn ngữ.
    fn language(&mut self, doc: DocId, lang: Lang) -> SinkResult;
    /// Tiến độ, tối đa 4 lần mỗi giây.
    fn status(&mut self, status: &Status);
}

/// Việc nền đang làm gì, để hiện ở sidebar và thanh dưới của pane.
#[derive(Clone, Debug, PartialEq)]
pub enum Activity {
    Idle,
    /// Đang mở file và trích chữ.
    Checking,
    Ocr,
    /// Còn trang chờ OCR nhưng đang nhường AI.
    WaitingForAi,
    /// Người dùng tạm dừng và còn trang chờ.
    Paused,
    /// Không làm tiếp được: thiếu PDFium, hết đĩa, worker không chạy.
    Blocked(String),
    /// Chỉ trang quét là không đọc được, vì không chạy được Tesseract hoặc thiếu tiếng Việt.
    OcrBlocked(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub activity: Activity,
    /// Trang đang OCR.
    pub ocr: Vec<(DocId, PageIx)>,
    /// Người dùng đang tạm dừng OCR, kể cả khi `activity` là việc khác hay trang cuối còn làm nốt.
    pub paused: bool,
    pub docs: Vec<DocProgress>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DocProgress {
    pub doc: DocId,
    pub pending: u32,
    pub need_ocr: u32,
    pub ready: u32,
    pub failed: u32,
    /// Một worker đang làm file này.
    pub busy: bool,
    /// Không mở được file: các trang chờ đứng yên tới khi file được mở lại.
    pub stuck: bool,
}
