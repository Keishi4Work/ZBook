//! `<data_dir>/logs/zbook.log`. Không bao giờ ghi nội dung tài liệu hay câu hỏi.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

const MAX_BYTES: u64 = 5 * 1024 * 1024;

pub struct Log {
    file: Mutex<Option<File>>,
    pub path: PathBuf,
}

impl Log {
    /// Không mở được thì chỉ ghi ra stderr: thiếu log không được cản app chạy.
    pub fn open(data_dir: &Path) -> Self {
        let dir = data_dir.join("logs");
        let path = dir.join("zbook.log");
        let _ = std::fs::create_dir_all(&dir);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
            let _ = std::fs::rename(&path, dir.join("zbook.1.log"));
        }
        let file = OpenOptions::new().create(true).append(true).open(&path);
        Self {
            file: Mutex::new(file.ok()),
            path,
        }
    }

    pub fn line(&self, text: &str) {
        eprintln!("zbook: {text}");
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(file) = &mut *file {
            let now = jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S");
            let _ = writeln!(file, "{now} {text}");
        }
    }
}
