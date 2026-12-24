//! Giao diện GPUI của Zbook (07 mục 10). Không gọi SQLite, PDFium hay đọc đĩa: mọi việc như vậy đi qua
//! [`service::LibraryService`].

pub mod actions;
pub mod assets;
pub mod fake;
pub mod matcher;
pub mod model;
pub mod platform;
pub mod service;
pub mod strings;
pub mod theme;
pub mod ui;
pub mod views;
