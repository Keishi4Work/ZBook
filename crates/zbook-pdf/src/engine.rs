//! Nạp thư viện PDFium một lần cho cả tiến trình và khóa mọi lời gọi.

use crate::error::{Error, Result};
use crate::runtime::{self, Found};
use pdfium_render::prelude::Pdfium;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

static PDFIUM: OnceLock<Pdfium> = OnceLock::new();
/// `pdfium-render` chỉ khóa từng lời gọi C. Khóa này giữ trọn một thao tác, để mã lỗi của lần mở không lẫn giữa hai
/// luồng (chỉ xảy ra khi test chạy song song; app chỉ có một luồng vẽ).
static LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Gọi khi đang giữ [`lock`]. Nạp hỏng thì lần sau thử lại, để cài lại thư viện xong không phải mở lại app.
pub(crate) fn pdfium(_held: &MutexGuard<'static, ()>) -> Result<&'static Pdfium> {
    if let Some(p) = PDFIUM.get() {
        return Ok(p);
    }
    let name = Pdfium::pdfium_platform_library_name();
    let path = match runtime::locate("ZBOOK_PDFIUM", "pdfium", &name.to_string_lossy()) {
        Found::At(p) => p,
        Found::BadOverride(p) => {
            return Err(Error::Library(format!(
                "ZBOOK_PDFIUM trỏ tới {} nhưng không có file",
                p.display()
            )));
        }
        Found::Nowhere => {
            return Err(Error::Library(format!(
                "không thấy {} cạnh file exe hay trong runtime/pdfium",
                name.display()
            )));
        }
    };
    let bindings = Pdfium::bind_to_library(&path)
        .map_err(|e| Error::Library(format!("{}: {e:?}", path.display())))?;
    Ok(PDFIUM.get_or_init(|| Pdfium::new(bindings)))
}

/// Thử nạp thư viện, để app báo thiếu ngay lúc khởi động và test biết khi nào phải bỏ qua.
pub fn check_library() -> Result<()> {
    pdfium(&lock()).map(|_| ())
}
