//! Mọi hằng số chỉnh được nằm ở đây (07 mục đầu). Giá trị là điểm khởi đầu, chưa đo trên máy Keishi.

/// Nhân với `doc_id` để ra `page_id` của `text.db`.
pub const PAGES_PER_DOC: i64 = 100_000;

// Neo
pub const ANCHOR_QUOTE_MAX: usize = 2_000;
pub const ANCHOR_CONTEXT: usize = 32;
pub const ANCHOR_FUZZY_MIN: f32 = 0.85;
/// Đoạn trích ngắn hơn mức này dễ trùng ngẫu nhiên, nên ở trang kề phải khớp cả ngữ cảnh.
pub const ANCHOR_SHORT_QUOTE: usize = 12;
/// Neo vắt nhiều trang hơn mức này là dữ liệu hỏng, chỉ đọc tới đây.
pub const ANCHOR_MAX_PAGES: u32 = 16;

// Lớp chữ
pub const NO_TEXT_MAX_LETTERS: usize = 20;
pub const NO_TEXT_IMAGE_COVERAGE: f32 = 0.5;
pub const BROKEN_CHAR_RATIO: f32 = 0.05;
pub const BROKEN_WORD_RATIO: f32 = 0.15;
/// Dấu của VNI trùng hình với chữ Pháp, Bắc Âu ("où", "Noël"), nên đòi nhiều hơn hẳn. Chữ VNI thật khoảng 75%.
pub const BROKEN_VNI_RATIO: f32 = 0.30;
pub const SCAN_LAYER_MIN_VALID: f32 = 0.60;
/// Ít từ hơn mức này thì không chấm và không đoán ngôn ngữ.
pub const QUALITY_MIN_WORDS: usize = 10;
/// Số từ hỏng tối thiểu, để một công thức trên trang ít chữ không làm cả trang bị nhận dạng lại.
pub const BROKEN_MIN_WORDS: usize = 3;

// OCR
pub const OCR_DPI: u32 = 200;
pub const OCR_RETRY_DPI: u32 = 300;
pub const OCR_RETRY_BELOW: f32 = 0.70;
pub const OCR_BLURRY_BELOW: f32 = 0.70;
pub const PAGE_MAX_TRIES: u32 = 2;
pub const PAGE_MAX_CRASHES: u32 = 2;
pub const WORKER_SILENCE_MS: u64 = 60_000;

// Tìm
pub const SEARCH_FIRST_LIMIT: usize = 200;
pub const SEARCH_RANK_DELAY_MS: u64 = 150;
pub const SEARCH_PER_DOC: usize = 5;
pub const SEARCH_ALL_TERMS_BELOW: usize = 20;
pub const SNIPPET_CHARS: usize = 120;

// Đọc
pub const READ_WORDS_PER_MIN: u64 = 600;
pub const READ_MIN_MS: u64 = 8_000;
pub const READ_MAX_MS: u64 = 60_000;
pub const READ_UNKNOWN_MS: u64 = 30_000;
pub const READ_VISIBLE_FRAC: f32 = 0.5;
pub const READ_IDLE_MS: u64 = 60_000;
pub const READ_FLUSH_MS: u64 = 5_000;
/// Hai nhịp cách nhau quá mức này (máy ngủ, app treo) thì chỉ tính tới đây.
pub const READ_TICK_MAX_MS: u64 = 5_000;
