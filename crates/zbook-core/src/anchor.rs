//! Neo vào một đoạn PDF, link `zbook://`, và thuật toán tìm lại đoạn (07 mục 3.5).

use crate::ids::{DocHash, PageIx};
use serde::{Deserialize, Serialize};

/// Vị trí một ký tự: trang và số thứ tự ký tự Unicode trong `text` của trang.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TextPos {
    pub page: PageIx,
    pub ch: u32,
}

/// Một đoạn đã chọn. `end` là vị trí ngay sau ký tự cuối.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub doc: DocHash,
    pub start: TextPos,
    pub end: TextPos,
    pub text_rev: u32,
    /// Nguyên văn, tối đa `tuning::ANCHOR_QUOTE_MAX` ký tự.
    pub quote: String,
    /// `tuning::ANCHOR_CONTEXT` ký tự mỗi bên.
    pub before: String,
    pub after: String,
}

/// Phần nằm trong link của note. Hash bị cắt còn 8 byte và không có `quote`: chữ trong khối `>` đóng vai trò đó.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkTarget {
    pub doc_prefix: [u8; 8],
    pub start: TextPos,
    pub end: TextPos,
    pub text_rev: u32,
}

/// `zbook://doc/3f9a1c0be27d4418?p=42&s=1203&e=1388&r=1`, thêm `p2` khi vắt trang.
pub fn format_link(_anchor: &Anchor) -> String {
    unimplemented!()
}

pub fn parse_link(_url: &str) -> Option<LinkTarget> {
    unimplemented!()
}

/// Khối trích dẫn markdown để chèn vào note: các dòng `>`, dòng cuối là link nguồn.
pub fn to_markdown(_anchor: &Anchor, _doc_title: &str) -> String {
    unimplemented!()
}

/// Một trích dẫn tìm thấy trong file `.md`; nguồn của bảng `note_link`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteLink {
    /// Dòng chứa link, đếm từ 0.
    pub line: u32,
    /// Thứ tự link trong dòng.
    pub link_no: u32,
    pub target: LinkTarget,
    /// Chữ trích trong khối `>` phía trên link; rỗng khi link không nằm trong khối trích.
    pub quote: String,
}

pub fn scan_note(_markdown: &str) -> Vec<NoteLink> {
    unimplemented!()
}

/// Nơi `resolve` đọc chữ của trang. `zbook-store` hiện thực.
pub trait PageTexts {
    fn page_text(&self, page: PageIx) -> Option<PageText>;
    fn page_count(&self) -> u32;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageText {
    pub text: String,
    pub text_rev: u32,
}

/// Kết quả tìm lại đoạn. Ba dạng đầu cho biết đã qua bước nào.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// Đúng vị trí cũ.
    Exact { start: TextPos, end: TextPos },
    /// Chữ còn đó nhưng đã dời chỗ, hoặc chỉ khớp gần đúng.
    Moved {
        start: TextPos,
        end: TextPos,
        score: f32,
    },
    /// Chỉ mở được trang: "Không còn thấy đúng đoạn này".
    PageOnly(PageIx),
}

/// `before` và `after` rỗng khi tìm lại từ link trong note.
pub fn resolve(
    _texts: &dyn PageTexts,
    _start: TextPos,
    _end: TextPos,
    _text_rev: u32,
    _quote: &str,
    _before: &str,
    _after: &str,
) -> Resolved {
    unimplemented!()
}
