//! Giao diện GPUI của Zbook (07 mục 10). Không gọi SQLite, PDFium hay đọc đĩa: mọi việc như vậy đi qua
//! [`service::LibraryService`].

#![allow(
    clippy::single_range_in_vec_init,
    reason = "danh sách khoảng trang có đúng một khoảng là chuyện thường"
)]

pub mod actions;
pub mod ai;
pub mod assets;
pub mod fake;
pub mod listen;
pub mod matcher;
pub mod model;
pub mod platform;
pub mod service;
pub mod strings;
pub mod theme;
pub mod ui;
pub mod views;
