use pdfium_render::prelude::{PdfiumError, PdfiumInternalError};
use std::io;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Lỗi của crate này. Chuỗi trong lỗi là để ghi log; giao diện tự chọn câu cho người dùng theo biến thể.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("không tìm thấy file")]
    NotFound,
    #[error("không đọc được file: {0}")]
    Io(#[source] io::Error),
    /// File có mật khẩu mà chưa đưa mật khẩu nào.
    #[error("file cần mật khẩu")]
    PasswordRequired,
    /// Đã đưa mật khẩu nhưng sai.
    #[error("sai mật khẩu")]
    WrongPassword,
    /// Không phải PDF, hoặc hỏng tới mức PDFium không dựng lại được.
    #[error("file hỏng: {0}")]
    Broken(String),
    /// Kiểu mã hóa PDFium không hỗ trợ.
    #[error("kiểu bảo vệ của file chưa được hỗ trợ")]
    Unsupported,
    #[error("không có trang {0}")]
    NoSuchPage(u32),
    /// Vượt 12 megapixel: phải vẽ theo dải.
    #[error("trang quá lớn để vẽ một lần")]
    TooLarge,
    #[error("PDFium lỗi: {0}")]
    Pdfium(String),
    #[error("không nạp được thư viện PDFium: {0}")]
    Library(String),
    /// Luồng vẽ đã dừng, hoặc yêu cầu bị rút.
    #[error("yêu cầu vẽ đã bị rút")]
    Cancelled,
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::NotFound {
            Self::NotFound
        } else {
            Self::Io(e)
        }
    }
}

impl From<PdfiumError> for Error {
    fn from(e: PdfiumError) -> Self {
        Self::Pdfium(format!("{e:?}"))
    }
}

impl Error {
    /// Lỗi khi mở: PDFium gộp "thiếu" và "sai" mật khẩu thành một mã, tách lại theo việc có đưa mật khẩu hay không.
    pub(crate) fn from_open(e: PdfiumError, had_password: bool) -> Self {
        use PdfiumInternalError as I;
        match e {
            PdfiumError::PdfiumLibraryInternalError(I::PasswordError) if had_password => {
                Self::WrongPassword
            }
            PdfiumError::PdfiumLibraryInternalError(I::PasswordError) => Self::PasswordRequired,
            PdfiumError::PdfiumLibraryInternalError(I::SecurityError) => Self::Unsupported,
            PdfiumError::PdfiumLibraryInternalError(I::FormatError) => {
                Self::Broken("đây không phải PDF, hoặc file chưa được chép xong".into())
            }
            e => Self::Broken(format!("{e:?}")),
        }
    }
}
