//! Phân tích ô tìm và sinh biểu thức FTS5 (07 mục 6.2).

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Column {
    Body,
    Fold,
}

/// Ô tìm đã phân tích. Không bao giờ nối chữ người dùng thẳng vào cú pháp FTS5.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Cả ô nằm trong dấu ngoặc kép: khớp chính xác, từ cuối không phải tiền tố, không chạy S3.
    pub exact: bool,
    pub terms: Vec<Term>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    /// Dạng `Form::Body`.
    pub body: String,
    /// Dạng `Form::Fold`.
    pub fold: String,
    pub has_diacritics: bool,
}

impl Query {
    pub fn parse(_input: &str) -> Self {
        unimplemented!()
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Các cột phải hỏi theo thứ tự ưu tiên: có từ mang dấu thì `Body` rồi `Fold`, không thì chỉ `Fold`.
    pub fn columns(&self) -> &'static [Column] {
        unimplemented!()
    }

    /// Cụm, từ cuối là tiền tố trừ khi `exact`. Ví dụ `fold:"ky vong co dieu k"*`.
    pub fn phrase_match(&self, _col: Column) -> Option<String> {
        unimplemented!()
    }

    /// `AND` các từ (bước S3). `None` khi `exact` hoặc dưới 2 từ.
    pub fn all_terms_match(&self, _col: Column) -> Option<String> {
        unimplemented!()
    }

    /// Mọi chỗ khớp trong một trang, theo ký tự của `text` gốc, để tô sáng và cắt đoạn trích.
    /// Khớp cụm trước; không có cụm nào thì từng từ. Chỗ khớp đúng dấu có `accent_exact`.
    pub fn find_in(&self, _text: &str) -> Vec<Hit> {
        unimplemented!()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub range: Range<u32>,
    pub accent_exact: bool,
    /// Khớp cả cụm (true) hay chỉ một từ của ô tìm (false).
    pub phrase: bool,
}

/// Đoạn trích quanh một chỗ khớp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snippet {
    /// Một dòng, `\n` đã thành dấu cách, có `…` ở đầu hoặc cuối khi bị cắt.
    pub text: String,
    /// Khoảng ký tự trong `text` cần tô.
    pub marks: Vec<Range<u32>>,
}

/// Cắt khoảng `width` ký tự quanh `hits[focus]`, không cắt giữa từ.
pub fn snippet(_text: &str, _hits: &[Hit], _focus: usize, _width: usize) -> Snippet {
    unimplemented!()
}
