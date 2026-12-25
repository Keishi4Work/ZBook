//! Hợp đồng giữa [`super::PdfView`] và phần vẽ trang. Giao diện không gọi PDFium (07 mục 4.1).

use super::outline::Heading;
use crate::model::search::QuotePlace;
use crate::service::PaperTheme;
use gpui::{App, RenderImage, SharedString, Task};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use zbook_core::anchor::TextPos;
use zbook_core::{DocId, NoteId, PageIx};

/// Chiều cao một dải ảnh, theo pixel thiết bị.
pub const STRIP: u32 = 512;
/// Một yêu cầu không đòi quá bấy nhiêu pixel (07 mục 7.2).
pub const MAX_REQUEST_PIXELS: u32 = 12_000_000;
/// Trang không vẽ rộng hơn mức này: cạnh texture mà GPU nào cũng nhận.
pub const MAX_PAGE_WIDTH: u32 = 8192;

/// Cỡ trang theo point, đã xoay và cắt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

/// Lý do không mở được, đã là câu cho người dùng ở tầng giao diện.
#[derive(Clone, Debug, PartialEq)]
pub enum OpenError {
    Missing,
    NeedsPassword,
    WrongPassword,
    /// Một câu lý do, không phải mã lỗi của PDFium.
    Broken(SharedString),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urgency {
    Focused,
    Visible,
    /// Sắp cuộn tới.
    Ahead,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageRequest {
    pub page: PageIx,
    /// Cỡ ảnh cả trang, theo pixel thiết bị.
    pub width: u32,
    pub height: u32,
    /// Các dải cần có. Nguồn được phép trả thêm dải khác của cùng trang.
    pub strips: Range<u32>,
    pub paper: PaperTheme,
    pub urgency: Urgency,
}

/// Dải `index` bắt đầu ở dòng pixel `index * STRIP` của trang.
#[derive(Clone)]
pub struct PageStrip {
    pub index: u32,
    pub image: Arc<RenderImage>,
}

pub type CharBox = [u16; 4];

/// Chữ của trang kèm hộp từng ký tự, mỗi chiều chuẩn hóa về `0..=65535` (07 mục 3.4).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageText {
    pub chars: Vec<char>,
    pub boxes: Vec<CharBox>,
}

/// Đoạn đã tô. `color` là chỉ số trong bảng 4 màu: vàng, xanh lá, xanh dương, hồng.
#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub id: SharedString,
    pub start: TextPos,
    pub end: TextPos,
    pub color: u8,
}

/// Một đoạn đã trích vào ghi chú (NOTE-06).
#[derive(Clone, Debug, PartialEq)]
pub struct QuoteMark {
    pub note: NoteId,
    pub quote: QuotePlace,
    /// Chỗ của đoạn theo chữ hiện có của PDF.
    pub start: TextPos,
    pub end: TextPos,
}

/// Bỏ [`Task`] là rút yêu cầu, trang chưa vẽ thì không vẽ nữa.
pub trait PdfSource: 'static {
    fn open(
        &self,
        doc: DocId,
        path: PathBuf,
        password: Option<String>,
        cx: &App,
    ) -> Task<Result<Vec<PageSize>, OpenError>>;

    /// Ảnh phải trong suốt ở chỗ là giấy: highlight và vùng chọn nằm dưới ảnh trang.
    fn render(
        &self,
        doc: DocId,
        request: PageRequest,
        cx: &App,
    ) -> Task<anyhow::Result<Vec<PageStrip>>>;

    /// Trang đang xem ở mỗi pane, pane đang focus đứng trước: việc nền làm các trang này trước.
    fn set_views(&self, views: Vec<(DocId, PageIx)>);

    /// Người dùng bấm "Thử lại" ở trang không hiện được: vẽ kể cả khi trang từng làm sập app.
    fn retry_page(&self, doc: DocId, page: PageIx);

    /// `None`: trang chưa trích hoặc chưa nhận dạng chữ xong.
    fn text(&self, doc: DocId, page: PageIx, cx: &App) -> Task<anyhow::Result<Option<PageText>>>;

    /// Các đoạn đã trích, kể cả vào ghi chú của project khác.
    fn quotes(&self, doc: DocId, cx: &App) -> Task<anyhow::Result<Vec<QuoteMark>>>;

    /// Việc nền từng kết luận file này hỏng: đọc lại từ đầu.
    fn reopen(&self, doc: DocId);

    /// Mục lục có sẵn trong file, theo thứ tự trong file. `None`: việc nền chưa đọc tới.
    fn outline(&self, doc: DocId, cx: &App) -> Task<anyhow::Result<Option<Vec<Heading>>>>;

    fn highlights(&self, doc: DocId, cx: &App) -> Task<anyhow::Result<Vec<Highlight>>>;
    fn add_highlight(
        &self,
        doc: DocId,
        start: TextPos,
        end: TextPos,
        color: u8,
        cx: &App,
    ) -> Task<anyhow::Result<Highlight>>;
    fn recolor_highlight(&self, id: &str, color: u8, cx: &App) -> Task<anyhow::Result<()>>;
    fn remove_highlight(&self, id: &str, cx: &App) -> Task<anyhow::Result<()>>;
    /// Hoàn tác [`Self::remove_highlight`] trong cùng phiên.
    fn restore_highlight(&self, id: &str, cx: &App) -> Task<anyhow::Result<()>>;
}
