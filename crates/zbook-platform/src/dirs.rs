//! Thư mục của app (07 mục 3.1).

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dirs {
    /// Chứa `config.json`.
    pub config: PathBuf,
    /// Chứa hai DB, sao lưu, nháp, model, log.
    pub data: PathBuf,
    /// Thư mục Tài liệu của người dùng; project mới nằm trong `Zbook/` ở đây.
    pub documents: PathBuf,
}

const NAME: &str = if cfg!(windows) { "Zbook" } else { "zbook" };

/// `None` khi hệ điều hành không cho biết thư mục nhà.
///
/// `ZBOOK_DATA_DIR` đặt cả cấu hình lẫn dữ liệu vào một thư mục, để chạy thử không đụng dữ liệu thật.
pub fn locate() -> Option<Dirs> {
    let home = ::dirs::home_dir();
    let documents = ::dirs::document_dir().or_else(|| Some(home.clone()?.join("Documents")));
    if let Some(dir) = std::env::var_os("ZBOOK_DATA_DIR").filter(|d| !d.is_empty()) {
        let dir = std::path::absolute(dir).ok()?;
        return Some(Dirs {
            documents: documents.unwrap_or_else(|| dir.clone()),
            config: dir.clone(),
            data: dir,
        });
    }
    Some(Dirs {
        config: ::dirs::config_dir()?.join(NAME),
        data: ::dirs::data_local_dir()?.join(NAME),
        documents: documents?,
    })
}
