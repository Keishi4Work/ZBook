//! Ranh giới giữa luồng dạy học và nơi chạy model.

use async_trait::async_trait;
use futures::stream::BoxStream;
use serde_json::Value;
use zbook_core::gate::PassageSet;

/// Vì sao AI không dùng được. Giao diện chọn thẻ trạng thái theo giá trị này.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Chưa chọn hoặc chưa tải model.
    NoModel,
    /// Người dùng tắt AI.
    TurnedOff,
    /// Server chết quá số lần cho phép, hoặc không khởi động được ở bậc nào.
    Failed,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum AiError {
    #[error("AI không sẵn sàng: {0:?}")]
    Unavailable(Reason),
    /// Server mất kết nối hoặc chết giữa lượt, sau khi đã thử lại.
    #[error("mất kết nối tới model: {0}")]
    Transport(String),
    /// Server trả lỗi cho riêng lượt này, ví dụ prompt dài quá.
    #[error("model từ chối yêu cầu: {0}")]
    Rejected(String),
    /// Nguồn đoạn (tìm kiếm, đọc trang) lỗi.
    #[error("không đọc được nguồn: {0}")]
    Source(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readiness {
    pub model_id: String,
    /// Bậc trong thang VRAM, 0 là nhanh nhất.
    pub rung: usize,
    /// Đang chạy thấp hơn bậc 0: giao diện báo "Sẽ chậm hơn".
    pub slower: bool,
}

/// Thao tác của lượt gọi. Dùng cho nhật ký, cho model giả và cho bộ eval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    Define,
    AskPoint,
    AskRespond,
    AskSmaller,
    AskExplain,
    /// Đáp án chỉ cho hai bước kiểm lời dẫn và lời thử dùng, không bao giờ tới người học hay tới lượt soạn lời dẫn.
    Solve,
    LeakCheck,
    /// So lời thử với đáp án, trước khi nói "đúng hướng".
    AttemptCheck,
    Keywords,
    KeyPoints,
    CheckClaims,
    CheckCoverage,
    LinkQuestion,
    Dispute,
    Summary,
}

/// Một lượt gọi model. Trường `system` không đặt tay được: đoạn trích chỉ vào prompt
/// qua một [`PassageSet`], tức là đã qua cổng đọc (`07` mục 9.5).
#[derive(Clone, Debug)]
pub struct GenRequest {
    op: Op,
    system: String,
    user: String,
    schema: Value,
    max_tokens: u32,
    seed: u32,
}

impl GenRequest {
    pub fn new(
        op: Op,
        passages: &PassageSet,
        user: String,
        schema: Value,
        max_tokens: u32,
    ) -> Self {
        Self {
            op,
            system: crate::prompt::system(passages),
            user,
            schema,
            max_tokens,
            seed: 1,
        }
    }

    /// Lượt sinh từ khóa hai ngôn ngữ: chỉ thấy câu hỏi, không thấy đoạn nào.
    pub fn without_passages(op: Op, user: String, schema: Value, max_tokens: u32) -> Self {
        Self {
            op,
            system: crate::prompt::RULES.trim().to_owned(),
            user,
            schema,
            max_tokens,
            seed: 1,
        }
    }

    /// Cùng prompt, seed khác: dùng cho lần thử lại và lần kiểm thứ hai.
    pub fn with_seed(mut self, seed: u32) -> Self {
        self.seed = seed;
        self
    }

    pub fn op(&self) -> Op {
        self.op
    }
    pub fn system(&self) -> &str {
        &self.system
    }
    pub fn user(&self) -> &str {
        &self.user
    }
    pub fn schema(&self) -> &Value {
        &self.schema
    }
    pub fn max_tokens(&self) -> u32 {
        self.max_tokens
    }
    pub fn seed(&self) -> u32 {
        self.seed
    }
}

/// Chữ thô của model. Không phải kiểu để hiển thị: phải qua `verify` trước.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawModelText(pub(crate) String);

impl RawModelText {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
    /// Cho nhật ký và bộ eval, không cho view.
    pub fn as_raw(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timings {
    /// Token prompt phải đọc lại, không tính phần lấy từ cache.
    pub prompt_tokens: u32,
    pub prompt_per_second: f64,
    pub predicted_tokens: u32,
    pub predicted_per_second: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Chunk {
    Text(RawModelText),
    /// Mảnh cuối. `truncated` khi model dừng vì hết `max_tokens`.
    Done {
        truncated: bool,
        timings: Option<Timings>,
    },
}

pub type ChunkStream = BoxStream<'static, Result<Chunk, AiError>>;

#[async_trait]
pub trait LlmBackend: Send + Sync {
    /// Khởi động model nếu cần. Trả về ngay khi đã sẵn sàng.
    async fn ensure_ready(&self) -> Result<Readiness, AiError>;
    /// Hủy bằng cách drop stream: đóng kết nối thì server ngừng sinh.
    async fn generate(&self, req: GenRequest) -> Result<ChunkStream, AiError>;
}
