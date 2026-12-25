//! Lỗi của kho.

use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("sqlite: {0}")]
    Sqlite(rusqlite::Error),
    /// Truy vấn bị thay bằng truy vấn mới hơn. Bỏ qua, không báo người dùng.
    #[error("truy vấn đã bị hủy")]
    Cancelled,
    /// Một file DB hoặc chỉ mục hỏng lúc đang chạy.
    #[error("dữ liệu hỏng: {0}")]
    Corrupt(String),
    /// DB do bản app mới hơn tạo. Không đụng vào để khỏi mất dữ liệu.
    #[error("{db} có phiên bản {found}, app chỉ biết tới {known}")]
    NewerSchema {
        db: &'static str,
        found: u32,
        known: u32,
    },
    #[error("không tìm thấy {0}")]
    NotFound(&'static str),
    #[error("dữ liệu không hợp lệ: {0}")]
    Invalid(String),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    /// Lệnh bị panic; luồng kho vẫn chạy và phần ghi dở đã được hoàn lại.
    #[error("lệnh bị panic: {0}")]
    Panicked(String),
    /// Giao dịch gộp không commit được, nên không lệnh nào trong đó được ghi.
    #[error("không ghi được: {0}")]
    CommitFailed(String),
    /// Kho đã đóng.
    #[error("kho đã đóng")]
    Closed,
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode as C;
        match e.sqlite_error_code() {
            Some(C::OperationInterrupted) => Self::Cancelled,
            Some(C::DatabaseCorrupt | C::NotADatabase) => Self::Corrupt(e.to_string()),
            _ => Self::Sqlite(e),
        }
    }
}

impl Error {
    pub fn is_cancelled(&self) -> bool {
        matches!(self, Self::Cancelled)
    }

    /// Hết đĩa: dừng OCR và tải model (07 mục 12.1).
    pub fn is_disk_full(&self) -> bool {
        match self {
            Self::Sqlite(e) => e.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull),
            Self::Io { source, .. } => source.kind() == std::io::ErrorKind::StorageFull,
            // Câu của SQLite cho `SQLITE_FULL`; mã lỗi đã mất khi báo lại cho từng lệnh của giao dịch gộp
            Self::CommitFailed(why) => why.contains("disk is full"),
            _ => false,
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }
}
