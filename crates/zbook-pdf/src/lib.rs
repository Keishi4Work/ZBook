//! Bọc PDFium: mở file, kích thước trang, mục lục, trích chữ kèm tọa độ, vẽ trang.
//!
//! Hai cách dùng: worker gọi thẳng [`PdfFile`]; tiến trình chính chỉ đi qua [`RenderThread`], vì PDFium không an
//! toàn đa luồng và luồng giao diện không được gọi nó (`docs/07-architecture.md` mục 4.1).

mod bitmap;
mod engine;
mod error;
mod file;
mod geometry;
mod marker;
mod reader;
mod render_thread;
pub mod runtime;
mod text;

pub use bitmap::{Bitmap, GrayImage, PaperTone};
pub use engine::check_library;
pub use error::{Error, Result};
pub use file::{MAX_FULL_PIXELS, OutlineItem, PageSize, PdfFile, Strip, needs_strips, pixel_size};
pub use geometry::{CharBox, to_unit};
pub use marker::{DrawMark, take_mark};
pub use render_thread::{
    DocLayout, OPEN_DOCS, Priority, RenderSpec, RenderThread, Rendered, Ticket,
};
pub use text::{PageExtract, StyleRun};
