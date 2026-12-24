//! Tính trang đã đọc (05 mục 4.6, 07 mục 7.4). Hàm thuần, đồng hồ do bên ngoài đưa vào.

use crate::ids::{DocId, PageIx};

/// Một trang đang nhìn thấy trong một pane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisiblePage {
    pub doc: DocId,
    pub page: PageIx,
    /// Phần của trang đang hiện, 0 đến 1.
    pub page_frac: f32,
    /// Phần khung nhìn mà trang chiếm, 0 đến 1.
    pub viewport_frac: f32,
    /// Số từ, `None` khi trang còn chờ OCR.
    pub word_count: Option<u32>,
    pub already_read: bool,
    /// Đang xem trước từ kết quả tìm: không tính.
    pub preview: bool,
}

/// Một nhịp báo cáo từ các view, khoảng mỗi giây.
#[derive(Clone, Debug, Default)]
pub struct Tick<'a> {
    /// Đồng hồ đơn điệu, mili giây.
    pub now_ms: u64,
    pub window_focused: bool,
    /// Lần thao tác cuối, cùng đồng hồ với `now_ms`.
    pub last_input_ms: u64,
    /// Mọi pane PDF đang nhìn thấy, kể cả khi focus ở note.
    pub visible: &'a [VisiblePage],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadEvent {
    /// Thời gian xem cần cộng vào `page_read.dwell_ms`.
    Dwell {
        doc: DocId,
        page: PageIx,
        add_ms: u64,
    },
    /// Phát đúng một lần cho mỗi trang.
    PageBecameRead { doc: DocId, page: PageIx },
}

#[derive(Debug, Default)]
pub struct ReadTracker {
    _private: (),
}

impl ReadTracker {
    /// Nạp thời gian đã tích từ DB khi mở file.
    pub fn seed(&mut self, _doc: DocId, _page: PageIx, _dwell_ms: u64) {
        unimplemented!()
    }

    pub fn tick(&mut self, _tick: &Tick<'_>) -> Vec<ReadEvent> {
        unimplemented!()
    }

    /// Người dùng đánh dấu "chưa đọc": thời gian về 0, chỉ tự thành đã đọc sau một lần xem mới đủ lâu.
    pub fn reset(&mut self, _doc: DocId, _page: PageIx) {
        unimplemented!()
    }

    /// Phần thời gian chưa phát ra, gọi khi rời trang hoặc thoát app.
    pub fn flush(&mut self) -> Vec<ReadEvent> {
        unimplemented!()
    }
}

/// Thời gian cần để tính là đã đọc.
pub fn required_dwell_ms(_word_count: Option<u32>) -> u64 {
    unimplemented!()
}
