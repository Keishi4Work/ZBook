//! Lệnh cài phần mềm mà app dùng nhưng không đóng kèm.

/// Lệnh cài Tesseract kèm tiếng Việt và tiếng Anh. `None` khi không biết trình quản lý gói của máy.
pub fn tesseract() -> Option<&'static str> {
    let has = |name: &str| std::path::Path::new("/usr/bin").join(name).exists();
    if has("dnf") {
        Some("sudo dnf install tesseract tesseract-langpack-vie")
    } else if has("apt") {
        Some("sudo apt install tesseract-ocr tesseract-ocr-vie")
    } else {
        None
    }
}
