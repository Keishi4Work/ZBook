//! Nhập PDF: băm file, worker trích chữ và OCR ở tiến trình riêng, giám sát worker (`docs/07-architecture.md` mục 5).
//!
//! Crate này không mở SQLite. Mọi kết quả đi qua [`IngestSink`], do `zbook` nối vào kho.

mod board;
mod import;
mod ocr;
mod process;
mod protocol;
mod schedule;
mod sink;
mod supervisor;
mod worker;

pub use board::{DocJob, KnownPage};
pub use import::{FileStamp, HashRun, Hashed, Picked, hash_file, pick};
pub use ocr::{Cancel, LANGS, OcrError, Tesseract, Word, parse_tsv, place_words};
pub use process::WorkerCommand;
pub use protocol::{FromWorker, OpenProblem, PageFault, Stage, ToWorker, read_frame, write_frame};
pub use schedule::{AHEAD, OcrGate, View, next_ocr};
pub use sink::{
    Activity, DocProgress, IngestSink, OcrReason, PageContent, PageState, SinkError, SinkResult,
    Status, TextSource,
};
pub use supervisor::{DIED, Ingest, IngestConfig, SILENT};
pub use worker::{Backend, BackendError, OpenedDoc, PdfBackend, run_worker, serve};
