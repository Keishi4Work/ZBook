//! Đường lưu note: chữ người dùng gõ luôn nằm ở ít nhất một chỗ trên đĩa (`docs/07` mục 8).
//!
//! Hai luồng độc lập cùng nhìn một [`shared::Shared`] cho mỗi note: `io-notes` ([`engine`]) ghi file
//! `.md`, `io-drafts` ([`drafts`]) ghi bản nháp khi file chưa nhận được chữ. Một luồng treo hoặc
//! sập không cản luồng kia. Giao diện chỉ dùng [`service`].

pub mod drafts;
#[cfg(test)]
mod durability;
pub mod engine;
pub mod fs;
mod leftovers;
mod moves;
pub mod names;
pub mod real_fs;
mod resolve;
pub mod service;
pub mod shared;
#[cfg(test)]
mod sim;
#[cfg(test)]
pub(crate) mod test_fs;
pub mod text;
pub mod trash_bin;
pub mod watch;

pub use drafts::DraftInfo;
pub use engine::{Choice, Deleted, DraftChoice, Inserted, NoteEvent, NoteRef, Offer};
pub use service::{Config, Durability, NoteEditor, NoteService, OpenNote};
pub use shared::{NoteId, NoteState};
pub use watch::ProjectWatch;

use std::io;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum NoteError {
    #[error("note đang mở ở một editor khác")]
    AlreadyOpen,
    #[error("note chưa mở")]
    NotOpen,
    #[error("không thấy file")]
    Missing,
    #[error("file không phải UTF-8")]
    NotText,
    #[error("đã có file tên này")]
    NameTaken,
    #[error("tên không hợp lệ")]
    BadName,
    #[error("ghi chú là một liên kết tới file khác, app không dời được")]
    Linked,
    #[error("còn bản nháp chưa quyết định giữ hay bỏ, hãy mở ghi chú đó trước")]
    HasDraft,
    #[error("chữ mới chưa vào được file ({0:?})")]
    Unsaved(NoteState),
    #[error("file vừa đổi lần nữa, hãy chọn lại")]
    ChangedAgain,
    #[error("luồng lưu note vừa khởi động lại, hãy thử lại")]
    Interrupted,
    #[error("bản nháp không đọc được")]
    BadDraft,
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub type Result<T> = std::result::Result<T, NoteError>;

/// Nhịp lưu, theo `docs/07` mục 8.2.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// Lưu sau chừng này kể từ lần gõ cuối.
    pub idle: Duration,
    /// Và không quá chừng này kể từ chữ đầu tiên chưa lưu.
    pub max_wait: Duration,
    /// Chữ chưa vào file sau chừng này thì vào nháp. Phải nhỏ hơn 2 giây (N9) một khoảng đủ để ghi.
    pub draft_after: Duration,
    /// Ba lần thử đầu cách nhau chừng này, rồi mới báo `Blocked`.
    pub retry_fast: Duration,
    /// Nhịp tự thử lại khi `Blocked` hoặc `Missing`.
    pub retry_slow: Duration,
    /// Gộp các sự kiện của watcher trong chừng này.
    pub watch_merge: Duration,
    /// Thời gian chờ file khi đóng, trước khi chờ nháp thay thế.
    pub flush_wait: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            idle: Duration::from_millis(500),
            max_wait: Duration::from_millis(1500),
            draft_after: Duration::from_millis(1600),
            retry_fast: Duration::from_millis(330),
            retry_slow: Duration::from_secs(5),
            watch_merge: Duration::from_millis(300),
            flush_wait: Duration::from_secs(2),
        }
    }
}
