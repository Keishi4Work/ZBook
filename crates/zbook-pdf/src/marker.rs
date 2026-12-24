//! Dấu "đang vẽ trang này" (07 mục 5.1): app sập trong PDFium thì lần mở sau biết trang nào gây ra.
//!
//! Dùng một lần ghi 16 byte tại chỗ thay cho ánh xạ bộ nhớ: dữ liệu nằm trong bộ đệm của hệ điều hành nên vẫn còn
//! khi tiến trình chết, và không cần mã `unsafe`.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;
use zbook_core::{DocId, PageIx};

const MAGIC: u32 = 0x5A42_4D31;
const OPENING: u32 = u32::MAX;

/// Việc PDFium đang làm dở khi app tắt đột ngột.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawMark {
    pub doc: DocId,
    /// `None`: đang mở file, chưa vẽ trang nào.
    pub page: Option<PageIx>,
}

pub(crate) struct Marker(File);

impl Marker {
    pub fn create(path: &Path) -> io::Result<Self> {
        let mut m = Self(
            OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(path)?,
        );
        m.write([0; 16])?;
        Ok(m)
    }

    fn write(&mut self, bytes: [u8; 16]) -> io::Result<()> {
        self.0.seek(SeekFrom::Start(0))?;
        self.0.write_all(&bytes)
    }

    /// Lỗi ghi bị bỏ qua: thiếu dấu chỉ làm mất một lần cộng, không được chặn việc vẽ.
    pub fn set(&mut self, mark: Option<DrawMark>) {
        let mut b = [0; 16];
        if let Some(DrawMark { doc, page }) = mark {
            b[..4].copy_from_slice(&MAGIC.to_le_bytes());
            b[4..8].copy_from_slice(&page.map_or(OPENING, |p| p.0).to_le_bytes());
            b[8..].copy_from_slice(&doc.0.to_le_bytes());
        }
        let _ = self.write(b);
    }
}

/// Đọc rồi xóa dấu của lần chạy trước. Gọi lúc khởi động, trước [`crate::RenderThread::start`].
/// Có dấu thì cộng một lần vào `doc.crash_pages`.
pub fn take_mark(path: &Path) -> Option<DrawMark> {
    let mut b = [0; 16];
    File::open(path).ok()?.read_exact(&mut b).ok()?;
    let _ = std::fs::remove_file(path);
    let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    if word(0) != MAGIC {
        return None;
    }
    let doc = DocId((u64::from(word(8)) | u64::from(word(12)) << 32) as i64);
    Some(DrawMark {
        doc,
        page: Some(word(4)).filter(|&p| p != OPENING).map(PageIx),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_survives_until_taken() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drawing");
        assert_eq!(take_mark(&path), None);
        for mark in [
            DrawMark {
                doc: DocId(1 << 40),
                page: Some(PageIx(7)),
            },
            DrawMark {
                doc: DocId(3),
                page: None,
            },
        ] {
            let mut m = Marker::create(&path).unwrap();
            m.set(Some(mark));
            drop(m); // như khi tiến trình chết: không ai xóa dấu
            assert_eq!(take_mark(&path), Some(mark));
            assert_eq!(take_mark(&path), None);
        }
        let mut m = Marker::create(&path).unwrap();
        m.set(Some(DrawMark {
            doc: DocId(3),
            page: None,
        }));
        m.set(None);
        assert_eq!(take_mark(&path), None);
    }
}
