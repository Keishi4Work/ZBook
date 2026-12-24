//! Chuẩn hóa chữ để đánh chỉ mục, tìm, và kiểm trích dẫn. Cả ba dùng **cùng** một hàm (07 mục 3.4).
//!
//! FTS5 không đổi `đ` thành `d`, nên việc bỏ dấu nằm ở đây.

use std::ops::Range;

/// Giữ dấu (cột `body`) hay bỏ dấu (cột `fold`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// NFC, chữ thường, nối từ gạch cuối dòng, `\n` thành dấu cách.
    Body,
    /// Như `Body`, rồi bỏ dấu và `đ` thành `d`.
    Fold,
}

/// Chuỗi đã chuẩn hóa kèm ánh xạ về chuỗi gốc. Mọi vị trí đếm theo **ký tự Unicode**, không phải byte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Normalized {
    pub text: String,
    /// `map[i]` là vị trí trong chuỗi gốc của ký tự thứ `i` trong `text`. Không giảm.
    /// Phần tử cuối là độ dài (ký tự) của chuỗi gốc, nên `map.len() == số ký tự + 1`.
    pub map: Vec<u32>,
}

impl Normalized {
    /// Đổi một khoảng ký tự của `text` về khoảng ký tự của chuỗi gốc.
    pub fn to_source(&self, _range: Range<u32>) -> Range<u32> {
        unimplemented!()
    }
}

/// Chuẩn hóa kèm ánh xạ.
pub fn normalize(_src: &str, _form: Form) -> Normalized {
    unimplemented!()
}

/// Như [`normalize`] nhưng chỉ lấy chuỗi; dùng cho cột FTS và so tên file.
pub fn normalize_str(_src: &str, _form: Form) -> String {
    unimplemented!()
}

/// Có dấu tiếng Việt hoặc chữ `đ` không. Từ có dấu tìm ở `body` trước (07 mục 6.2).
pub fn has_diacritics(_s: &str) -> bool {
    unimplemented!()
}

/// Tách từ đúng luật của tokenizer `unicode61`: dãy chữ và số. Trả về khoảng ký tự.
pub fn tokens(_normalized: &str) -> Vec<Range<u32>> {
    unimplemented!()
}
