//! Giao thức với worker (07 mục 5.1): khung `u32` (little-endian) độ dài rồi JSON, qua stdin và stdout.

use crate::sink::{OcrReason, PageContent};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use zbook_core::{DocId, PageIx};
use zbook_pdf::{OutlineItem, PageSize};

/// Trang dày nhất cũng chỉ vài trăm KB; quá mức này là luồng byte đã lệch khung.
const MAX_FRAME: u32 = 256 << 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToWorker {
    /// Phải gửi trước mọi việc khác về file này. `outline`: lấy cả mục lục.
    OpenDoc {
        doc: DocId,
        path: PathBuf,
        password: Option<String>,
        outline: bool,
    },
    Extract {
        doc: DocId,
        pages: Vec<PageIx>,
    },
    Ocr {
        doc: DocId,
        page: PageIx,
        dpi: u32,
    },
    /// Trang đang OCR làm nốt, chưa nhận trang mới.
    Pause,
    Resume,
    /// Bỏ mọi việc của file, kể cả trang đang làm.
    Cancel {
        doc: DocId,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromWorker {
    /// Gửi ngay khi biết cỡ trang. Có lấy mục lục thì gửi lần nữa kèm `outline`.
    DocInfo {
        doc: DocId,
        pages: Vec<PageSize>,
        outline: Option<Vec<OutlineItem>>,
    },
    PageText {
        doc: DocId,
        page: PageIx,
        content: PageContent,
    },
    PageNeedsOcr {
        doc: DocId,
        page: PageIx,
        reason: OcrReason,
    },
    PageFailed {
        doc: DocId,
        page: PageIx,
        fault: PageFault,
    },
    /// Báo trước mỗi bước có thể treo hoặc sập, để tiến trình chính biết worker chết ở đâu.
    Progress {
        doc: DocId,
        page: Option<PageIx>,
        stage: Stage,
    },
    Broken {
        doc: DocId,
        problem: OpenProblem,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Sắp gọi PDFium.
    Pdfium,
    /// Sắp chạy Tesseract.
    Tesseract,
    /// Xong một tin nhắn việc, sẵn sàng nhận việc mới.
    Idle,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum PageFault {
    /// Lỗi của riêng trang này.
    Page(String),
    /// Thiếu hoặc hỏng chương trình chạy kèm: trang nào cũng sẽ lỗi, nên không tính là một lần thử.
    Runtime(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum OpenProblem {
    PasswordRequired,
    WrongPassword,
    NotFound,
    /// Ổ đĩa hoặc quyền đọc: có thể tự hết.
    Unreadable(String),
    Broken(String),
    /// Kiểu mã hóa PDFium không hỗ trợ.
    Unsupported,
    /// Không nạp được PDFium.
    Runtime(String),
}

pub fn write_frame(out: &mut impl Write, msg: &impl Serialize) -> io::Result<()> {
    let body = serde_json::to_vec(msg)?;
    let len = u32::try_from(body.len()).ok().filter(|&n| n <= MAX_FRAME);
    let len = len.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "khung quá lớn"))?;
    out.write_all(&len.to_le_bytes())?;
    out.write_all(&body)?;
    out.flush()
}

/// `None`: đầu kia đã đóng, đúng ở ranh giới giữa hai khung.
pub fn read_frame<T: DeserializeOwned>(input: &mut impl Read) -> io::Result<Option<T>> {
    let mut len = [0; 4];
    match input.read(&mut len)? {
        0 => return Ok(None),
        n => input.read_exact(&mut len[n..])?,
    }
    let len = u32::from_le_bytes(len);
    if len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "khung quá lớn"));
    }
    let mut body = Vec::new();
    if input.take(u64::from(len)).read_to_end(&mut body)? < len as usize {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(Some(serde_json::from_slice(&body)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sink::TextSource;

    #[test]
    fn frames_round_trip() {
        let sent = [
            FromWorker::PageText {
                doc: DocId(7),
                page: PageIx(3),
                content: PageContent {
                    source: TextSource::Ocr,
                    text: "Kỳ vọng\n".into(),
                    geom: vec![[1, 2, 3, 65535]; 8],
                    quality: Some(0.91),
                },
            },
            FromWorker::PageFailed {
                doc: DocId(1),
                page: PageIx(0),
                fault: PageFault::Runtime("thiếu vie".into()),
            },
            FromWorker::Broken {
                doc: DocId(1),
                problem: OpenProblem::WrongPassword,
            },
            FromWorker::Progress {
                doc: DocId(1),
                page: None,
                stage: Stage::Idle,
            },
        ];
        let mut buf = Vec::new();
        for m in &sent {
            write_frame(&mut buf, m).unwrap();
        }
        let mut input = buf.as_slice();
        for m in &sent {
            assert_eq!(
                read_frame::<FromWorker>(&mut input).unwrap().as_ref(),
                Some(m)
            );
        }
        assert_eq!(read_frame::<FromWorker>(&mut input).unwrap(), None);
    }

    #[test]
    fn cut_or_garbled_stream_is_an_error() {
        let mut buf = Vec::new();
        write_frame(&mut buf, &ToWorker::Pause).unwrap();
        for cut in 1..buf.len() {
            assert!(
                read_frame::<ToWorker>(&mut &buf[..cut]).is_err(),
                "cắt ở {cut}"
            );
        }
        assert!(read_frame::<ToWorker>(&mut &b"\xff\xff\xff\xffxx"[..]).is_err());
        assert!(read_frame::<ToWorker>(&mut &b"\x02\0\0\0{}"[..]).is_err());
    }
}
