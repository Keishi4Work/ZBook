//! Phần AI nhìn từ giao diện (07 mục 9). Tắt AI hay chưa có model thì đọc, tìm và ghi chú vẫn đủ.

use anyhow::Result;
use gpui::{App, Task};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use zbook_ai::retrieve::PassageSource;
use zbook_ai::tutor::{SummaryTarget, Tutor};
use zbook_core::anchor::TextPos;
use zbook_core::gate::{PassageSet, SourceRef};
use zbook_core::{DocId, PageIx, ProjectId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AiState {
    /// Người dùng tắt AI.
    Off,
    /// Bản cài này không có `llama-server`.
    NoRuntime,
    #[default]
    NoModel,
    /// Đang kiểm file model người dùng vừa chọn.
    Checking,
    /// Có đủ, chưa chạy: lượt hỏi đầu tiên sẽ khởi động.
    Idle,
    Starting,
    Ready,
    Busy,
    /// Hỏng nhiều lần liền, chờ bấm "Thử lại".
    Failed,
}

impl AiState {
    /// Hỏi được ngay, kể cả khi còn phải chờ khởi động.
    pub fn can_ask(self) -> bool {
        matches!(self, Self::Idle | Self::Starting | Self::Ready | Self::Busy)
    }

    /// Model đã nằm trong bộ nhớ.
    pub fn is_up(self) -> bool {
        matches!(self, Self::Ready | Self::Busy)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    #[default]
    Full,
    /// GPU thiếu bộ nhớ nên một phần chạy bằng CPU.
    Partly,
    /// Không dùng được GPU.
    Cpu,
}

impl Speed {
    /// Vì sao chậm, để nói với người dùng.
    pub fn why_slow(self) -> Option<&'static str> {
        match self {
            Self::Full => None,
            Self::Partly => Some(crate::strings::AI_SLOWER),
            Self::Cpu => Some(crate::strings::AI_ON_CPU),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelFile {
    /// `id` trong `zbook_ai::model::models`.
    pub id: String,
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Loading {
    /// `rate`: byte mỗi giây, `None` khi chưa đủ lâu để biết.
    Running {
        rate: Option<u64>,
    },
    Paused,
    /// Mất mạng, có lại thì tự tải tiếp.
    Offline,
    /// Tải đủ rồi, đang so với bản gốc.
    Checking,
    /// Không khớp bản gốc, đã xóa.
    Damaged,
    /// Số byte cần, gồm phần chừa lại, và số byte còn trống.
    NoSpace {
        need: u64,
        free: u64,
    },
    /// Không ghi được vào thư mục này, như ổ ngoài đã rút.
    Unwritable(PathBuf),
    Failed(String),
}

/// Một file model đang tải hoặc tải dở.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    /// `id` trong `zbook_ai::model::models`.
    pub id: String,
    pub got: u64,
    pub total: u64,
    pub state: Loading,
}

impl Download {
    /// Đang tự chạy, không cần người dùng làm gì.
    pub fn is_running(&self) -> bool {
        matches!(
            self.state,
            Loading::Running { .. } | Loading::Offline | Loading::Checking
        )
    }

    /// Chỗ đang lưu không dùng được: chỉ còn cách chọn thư mục khác.
    pub fn needs_folder(&self) -> bool {
        matches!(self.state, Loading::NoSpace { .. } | Loading::Unwritable(_))
    }

    pub fn part(&self) -> f32 {
        self.got as f32 / self.total.max(1) as f32
    }

    pub fn percent(&self) -> u32 {
        (self.part() * 100.0) as u32
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AiInfo {
    pub state: AiState,
    /// Nạp sẵn model khi mở app.
    pub preload: bool,
    pub model: Option<ModelFile>,
    pub speed: Speed,
    /// Tối đa một file đang chạy.
    pub downloads: Vec<Download>,
    /// Các model đã có file trên máy, gồm cả model đang dùng.
    pub ready: Vec<ModelFile>,
}

impl AiInfo {
    /// File đang tải, không có thì file tải dở.
    pub fn download(&self) -> Option<&Download> {
        let running = self.downloads.iter().find(|d| d.is_running());
        running.or(self.downloads.first())
    }
}

/// Đoạn đang bôi đen.
#[derive(Clone, Debug, PartialEq)]
pub struct Selected {
    /// Các câu chạm vào vùng bôi đen, thêm câu hai bên khi còn ngắn: đủ ngữ cảnh để hỏi.
    pub passages: PassageSet,
    /// Chỉ các câu chạm vào vùng bôi đen: phần người học nhờ kiểm. Ngoài phần này thì không tính là "còn thiếu".
    pub exact: PassageSet,
    /// Đúng chữ người dùng bôi đen, gọn thành một dòng.
    pub term: String,
    /// Bôi đen dài quá mức đọc một lần: hai phần trên chỉ có đoạn đầu.
    pub cut: bool,
}

/// Phần sách người học xin tóm tắt.
#[derive(Clone, Debug)]
pub struct Section {
    /// `None`: chỉ là các trang liền nhau, không phải một mục của sách.
    pub title: Option<String>,
    pub pages: Range<u32>,
    pub target: SummaryTarget,
}

/// Một lượt vừa xong, để giữ lại trên máy này.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnLog {
    pub project: ProjectId,
    pub op: &'static str,
    /// Gom các lượt của một câu hỏi.
    pub session: String,
    /// Đếm từ 1.
    pub turn: u32,
    pub trigger: &'static str,
    pub attempt: Option<i64>,
    pub doc: DocId,
    /// `None`: câu tự gõ, không về đoạn nào.
    pub span: Option<(TextPos, TextPos)>,
    pub input: Option<String>,
    /// JSON những gì người học đã thấy.
    pub output: String,
    pub outcome: &'static str,
    /// Các trang đã gửi cho model.
    pub pages: Vec<SourceRef>,
    pub took_ms: u64,
}

pub trait AiService: 'static {
    fn info(&self) -> AiInfo;

    /// Báo mỗi khi [`Self::info`] đổi. Chỉ một nơi nghe.
    fn changes(&self) -> Option<flume::Receiver<()>>;

    /// Lấy lại cho mỗi câu hỏi mới: đổi model thì nó khác.
    fn tutor(&self) -> Tutor;

    /// Tìm trong mọi PDF của project, cho câu hỏi tự gõ.
    fn library(&self, project: ProjectId) -> Arc<dyn PassageSource>;

    fn selected(&self, doc: DocId, span: (TextPos, TextPos), cx: &App) -> Task<Result<Selected>>;

    /// Mục hoặc trang mà `question` gọi tên, không có thì mục đang đọc. `here`: trang và phần của trang nằm trên
    /// chỗ đang đọc.
    fn section(
        &self,
        doc: DocId,
        here: (PageIx, f32),
        question: String,
        cx: &App,
    ) -> Task<Result<Section>>;

    /// Ghi nhật ký, không ai chờ. Hỏng thì chỉ mất một dòng nhật ký.
    fn log(&self, turn: TurnLog);

    /// Dùng file model có sẵn, tại chỗ. Đọc hết vài GB để kiểm nên mất vài chục giây.
    fn choose_model(&self, path: PathBuf, cx: &App) -> Task<Result<()>>;

    /// Tải model `id`, hoặc tải tiếp. Model khác đang tải thì tạm dừng. `to`: lưu vào thư mục này.
    fn download(&self, id: &str, to: Option<PathBuf>);

    fn pause_download(&self);

    /// Bỏ phần đã tải của model `id`.
    fn drop_download(&self, id: &str);

    /// Đổi sang model `id`, file của nó đã có trên máy.
    fn use_model(&self, id: &str, cx: &App) -> Task<Result<()>>;

    /// Xóa hẳn file của model `id`. Đang dùng nó thì AI dừng trước.
    fn remove_model(&self, id: &str, cx: &App) -> Task<Result<()>>;

    fn set_enabled(&self, on: bool);

    fn set_preload(&self, on: bool);

    /// Cửa sổ vừa được dùng tới, hoặc vừa bị bỏ đó: model được nạp sẵn chỉ ở lại khi còn người dùng.
    fn set_active(&self, active: bool);

    /// Dừng rồi chạy lại ngay, thử từ mức nhanh nhất.
    fn restart(&self);

    fn retry(&self);
}
