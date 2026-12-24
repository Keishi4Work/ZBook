//! Chấm lớp chữ của một trang: dùng được, trống, hay hỏng (07 mục 5.2).

/// Kết luận cho một trang có lớp chữ sẵn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextLayer {
    Usable,
    /// Quá ít chữ và trang chủ yếu là ảnh.
    NoText,
    /// TCVN3, VNI, ký tự rác, hoặc chữ nhúng của máy quét quá sai.
    Broken,
}

/// Điều PDFium cho biết về trang, ngoài chuỗi chữ.
#[derive(Clone, Debug, Default)]
pub struct PageFacts<'a> {
    pub text: &'a str,
    pub font_names: &'a [String],
    /// Tỉ lệ diện tích trang bị ảnh che, 0 đến 1.
    pub image_coverage: f32,
    /// Chữ tàng hình nằm trên ảnh (do phần mềm quét nhúng).
    pub invisible_text: bool,
}

pub fn classify(_facts: &PageFacts<'_>) -> TextLayer {
    unimplemented!()
}

/// Tỉ lệ từ là âm tiết tiếng Việt hoặc từ tiếng Anh hợp lệ, 0 đến 1. `None` khi có quá ít từ để chấm.
pub fn valid_word_ratio(_text: &str) -> Option<f32> {
    unimplemented!()
}

/// Độ tin cậy OCR của trang, 0 đến 1: trung bình theo từ, trọng số là độ dài. `words` là (chữ, tin cậy 0..100).
pub fn ocr_quality(_words: &[(String, f32)]) -> f32 {
    unimplemented!()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Vi,
    En,
    Mixed,
}

/// Đoán ngôn ngữ từ chữ đã trích, cho `doc_ref.lang`.
pub fn guess_lang(_text: &str) -> Option<Lang> {
    unimplemented!()
}
