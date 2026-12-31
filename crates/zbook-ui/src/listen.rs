//! Phần nghe sách nhìn từ giao diện (`docs/11-nghe-sach.md`). Chưa tải giọng thì mọi phần khác của app vẫn đủ.

use crate::ai::Download;
use anyhow::Result;
use gpui::{App, Task};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use zbook_core::DocId;

pub use zbook_audio::export::{Job, Report, Step, Target};
pub use zbook_audio::kit::{
    Kit, Reader, any_reader, cast, english_reader, english_readers, reader, readers,
};
pub use zbook_audio::narrator::{Command, Exporting, Phase, View};
pub use zbook_audio::script::{Chapter, Pause, Sentence, Span, Word};

/// Các mức tốc độ nghe.
pub const RATES: [f64; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// Tô chỗ đang đọc.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Paint {
    /// Câu nhạt, từ đậm. Thiếu gói căn chữ thì chỉ có câu.
    #[default]
    Words,
    Sentence,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VoiceState {
    /// Bản cài này thiếu thư viện chạy giọng đọc.
    #[default]
    NoRuntime,
    /// Chưa tải giọng.
    NoVoice,
    Ready,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VoiceInfo {
    pub state: VoiceState,
    /// Đã có gói căn chữ, để tô theo từ.
    pub words: bool,
    /// Đã có gói giọng chuyên tiếng Anh.
    pub english: bool,
    /// `id` là [`Kit::id`].
    pub downloads: Vec<Download>,
    /// `id` của giọng đang chọn.
    pub reader: String,
    /// `id` của giọng đọc các câu tiếng Anh, khi có [`Self::english`].
    pub english_reader: String,
    pub rate: f64,
    pub paint: Paint,
    /// Đang tạo giọng bằng gì. `None` khi chưa tạo câu nào.
    pub runs: Option<String>,
    /// Giọng đang đọc thử.
    pub sample: Option<String>,
    /// Vì sao không đọc thử được.
    pub problem: Option<String>,
}

impl VoiceInfo {
    pub fn download(&self, kit: Kit) -> Option<&Download> {
        self.downloads.iter().find(|d| d.id == kit.id())
    }
}

/// Một cuốn sách đang nghe hoặc đang xuất. Bỏ đi là dừng.
pub trait Talk: 'static {
    fn send(&self, command: Command);
    fn view(&self) -> View;
    /// Báo mỗi khi [`Self::view`] đổi.
    fn changes(&self) -> flume::Receiver<()>;
}

pub trait ListenService: 'static {
    fn info(&self) -> VoiceInfo;

    /// Báo mỗi khi [`Self::info`] đổi. Chỉ một nơi nghe.
    fn changes(&self) -> Option<flume::Receiver<()>>;

    /// Không chờ gì: mở sách xong hay hỏng thì [`View::phase`] nói.
    fn open(&self, doc: DocId) -> Arc<dyn Talk + Send + Sync>;

    /// Tải, hoặc tải tiếp. Gói khác đang tải thì đợi tới lượt.
    fn download(&self, kit: Kit);

    fn pause_download(&self);

    /// Bỏ phần đã tải dở.
    fn drop_download(&self, kit: Kit);

    /// Xóa hẳn file của gói. Không gọi khi còn sách đang mở.
    fn remove(&self, kit: Kit, cx: &App) -> Task<Result<()>>;

    /// Đổi giọng chính hoặc giọng tiếng Anh, tùy `id` thuộc danh sách nào.
    fn set_reader(&self, id: &str);

    fn set_rate(&self, rate: f64);

    fn set_paint(&self, paint: Paint);

    /// Đọc thử một câu bằng giọng này. `None`: thôi đọc.
    fn sample(&self, id: Option<&str>);

    /// Phần tiếng sẵn có sắp hết: việc nền phải nhường máy.
    fn set_hungry(&self, on: bool);

    /// Trang đầu của sách, PNG, để làm bìa file xuất. `None`: không vẽ được.
    fn cover(&self, doc: DocId, cx: &App) -> Task<Option<Vec<u8>>>;

    /// Số byte tiếng đã tạo: của một cuốn, hoặc của mọi cuốn.
    fn space(&self, doc: Option<DocId>, cx: &App) -> Task<u64>;

    /// Xóa tiếng đã tạo: của một cuốn, hoặc của mọi cuốn. Không gọi khi sách đó còn đang mở.
    fn clear(&self, doc: Option<DocId>, cx: &App) -> Task<Result<()>>;
}
