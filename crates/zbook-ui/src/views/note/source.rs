//! Hợp đồng giữa [`super::NoteView`] và đường lưu ghi chú (07 mục 8.2, 8.3). Giao diện không đọc, không ghi file.

use gpui::{App, SharedString, Task};
use std::any::Any;
use std::path::PathBuf;
use std::sync::Arc;
use zbook_core::NoteId;

/// Dữ liệu riêng của nguồn, giao diện chỉ giữ rồi đưa trả lại.
pub type Key = Arc<dyn Any + Send + Sync>;

#[derive(Clone, Debug, PartialEq)]
pub enum OpenError {
    /// Không còn file.
    Missing,
    /// Không phải UTF-8: Zbook không đụng vào.
    NotText,
    Failed(SharedString),
}

/// Chữ trong editor đang ở đâu so với file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaveState {
    /// Khớp file, hoặc đang chờ tới nhịp lưu.
    #[default]
    Ok,
    /// Hai bên cùng sửa: dừng ghi cho tới khi người dùng chọn.
    Conflict,
    /// File đã bị dời hoặc xóa.
    Missing,
    /// Không ghi được; vẫn đang tự thử lại.
    Blocked,
    /// Ghi chú đã vào Thùng rác.
    Deleted,
}

/// Bản mới trên đĩa, khi chữ trong editor chưa bị sửa.
#[derive(Clone)]
pub struct Reload {
    pub text: Arc<str>,
    pub key: Key,
}

/// Bản chưa lưu còn lại từ lần trước.
#[derive(Clone)]
pub struct Draft {
    pub text: Arc<str>,
    pub at_ms: i64,
    pub key: Key,
}

/// Tin có thể tới trễ, kể cả từ lần mở trước của cùng ghi chú: nội dung luôn hỏi lại [`NoteBuffer`].
#[derive(Clone)]
pub enum NoteChange {
    /// [`NoteBuffer::state`] vừa đổi.
    State,
    /// Vừa ghi xong một bản, có thể chưa phải bản mới nhất.
    Saved,
    Reload(Reload),
    /// [`NoteBuffer::lost`] vừa đổi.
    OnDisk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Bản của app khác ra file `<tên> (2).md`.
    KeepBoth,
    /// Bản trong Zbook; bản kia vào Thùng rác. File đã mất thì tạo lại.
    KeepMine,
    KeepOther,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftChoice {
    /// Nháp thành nội dung ghi chú; bản đang có vào Thùng rác.
    Restore,
    /// Nháp ra file `<tên> (2).md`.
    KeepBoth,
    /// Nháp vào Thùng rác.
    Discard,
}

pub struct OpenNote {
    pub text: Arc<str>,
    pub drafts: Vec<Draft>,
    pub buffer: Box<dyn NoteBuffer>,
    pub changes: flume::Receiver<NoteChange>,
}

/// Chữ của một ghi chú đang mở. Bỏ đi là đóng; nguồn lo ghi nốt.
pub trait NoteBuffer: Send {
    /// Gọi sau **mỗi** lần sửa, với toàn bộ nội dung, gồm cả phần bộ gõ đang ghép. Không chờ gì.
    fn edit(&mut self, text: Arc<str>);
    /// `false`: người dùng đã gõ thêm từ lúc file được đọc, hoặc lời mời là của lần mở trước; phải giữ chữ
    /// đang có. `true`: thay chữ
    /// trong editor bằng bản này, và không gọi [`Self::edit`] cho lần thay đó.
    #[must_use]
    fn accept(&mut self, reload: &Reload) -> bool;
    fn state(&self) -> SaveState;
    /// Lý do chữ chưa nằm ở đâu trên đĩa, kể cả nháp.
    fn lost(&self) -> Option<SharedString>;
    /// Mọi chữ đã nằm trong file.
    fn in_file(&self) -> bool;
    /// Bản của app khác khi đang [`SaveState::Conflict`].
    fn other(&self, cx: &App) -> Task<anyhow::Result<Arc<str>>>;
    fn choose(&self, choice: Choice, cx: &App) -> Task<anyhow::Result<()>>;
    fn settle_draft(
        &self,
        draft: &Draft,
        choice: DraftChoice,
        cx: &App,
    ) -> Task<anyhow::Result<()>>;
    /// Chép chữ hiện tại ra một file khác.
    fn save_as(&self, path: PathBuf, cx: &App) -> Task<anyhow::Result<()>>;
}

pub trait NoteSource: 'static {
    /// Bỏ [`Task`] trước khi xong thì ghi chú không được mở.
    fn open(&self, note: NoteId, cx: &App) -> Task<Result<OpenNote, OpenError>>;
    /// "Thử lại": xem lại đĩa ngay, không chờ nhịp tự thử.
    fn retry(&self);
    /// Trước khi thoát: đưa mọi chữ xuống đĩa, trả về ghi chú còn chưa nằm ở đâu, kể cả nháp.
    fn settle(&self, cx: &App) -> Task<Vec<NoteId>>;
}
