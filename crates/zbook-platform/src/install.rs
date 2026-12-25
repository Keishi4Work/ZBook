//! Lệnh cài phần mềm mà app dùng nhưng không đóng kèm.

/// Lệnh cài Tesseract kèm tiếng Việt và tiếng Anh. `None` khi không biết trình quản lý gói của máy.
pub fn tesseract() -> Option<&'static str> {
    let has = |name: &str| std::path::Path::new("/usr/bin").join(name).exists();
    // Ghi rõ cả tiếng Anh: Fedora và Arch không tự kéo gói đó về
    if has("dnf") {
        Some("sudo dnf install tesseract tesseract-langpack-vie tesseract-langpack-eng")
    } else if has("apt") {
        Some("sudo apt install tesseract-ocr tesseract-ocr-vie tesseract-ocr-eng")
    } else if has("pacman") {
        Some("sudo pacman -S tesseract tesseract-data-vie tesseract-data-eng")
    } else {
        None
    }
}
