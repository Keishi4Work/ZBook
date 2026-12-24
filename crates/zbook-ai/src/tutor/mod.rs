//! Ba thao tác dạy học: Hỏi (chỉ dẫn đường), Kiểm tra ý hiểu, Giải nghĩa. Kèm Tóm tắt.
//!
//! Model gắn nhãn và trỏ số câu; lượt, căn cứ và kết luận do `zbook_core` quyết định.

mod ask;
mod check;
mod look_up;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Mutex};

use async_stream::stream;
use futures::stream::BoxStream;
use futures::{Stream, StreamExt};
use serde_json::{Map, Value};
use zbook_core::gate::SourceRef;
use zbook_core::guide::Stop;
use zbook_core::verdict::{Headline, Label};
use zbook_core::verify::{Cited, Guided};

pub use ask::{AskEvent, AskSession, Opened, Reached};
pub use check::CheckSession;
pub use look_up::{OutlineItem, SummaryTarget, asks_for_summary};

use crate::backend::{AiError, Chunk, GenRequest, LlmBackend};
use crate::json_stream::Members;

pub type TurnStream = BoxStream<'static, TurnEvent>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
    FindingSource,
    CheckingHint,
    KeyPoints,
    /// "Đang so câu `done + 1`/`total`".
    Comparing {
        done: usize,
        total: usize,
    },
    Coverage,
    SecondCheck,
}

/// Một câu của người học, đã qua bước hạ nhãn.
#[derive(Clone, Debug, PartialEq)]
pub struct ClaimResult {
    /// Khoảng byte trong lời người học.
    pub span: Range<usize>,
    pub label: Label,
    pub source: Option<Cited>,
    /// Chỉ có ở "Chưa khớp".
    pub why: Option<Guided>,
    /// Phần gạch chân, nằm trong `span`. Chỉ có ở "Chưa khớp".
    pub wrong: Option<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Remark {
    pub span: Range<usize>,
    pub source: Cited,
    pub why: Guided,
}

/// Luôn hiện kèm nhãn "Kiến thức chung, không có trong tài liệu".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneralKnowledge(Guided);

impl GeneralKnowledge {
    pub fn text(&self) -> &str {
        self.0.text()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TurnEvent {
    Status(Status),
    Quote(Cited),
    OnTrack(Remark),
    OffTrack(Remark),
    Hint(Guided),
    Question(Guided),
    /// Tên bước ở lượt 3 của Hỏi.
    Step(Guided),
    Sentence {
        source: Cited,
        text: Guided,
    },
    General(GeneralKnowledge),
    /// Dàn ý dựng bằng code.
    Outline(Vec<OutlineItem>),
    /// Câu này đang được xem là khớp, chờ kiểm xong mới có nhãn: "đang kiểm lại".
    Rechecking(Range<usize>),
    Claim(ClaimResult),
    /// Câu gốc chứa ý chính chưa được nhắc tới. Chỉ vị trí, không viết hộ.
    Missing(Vec<Cited>),
    /// Đường lùi N13: chỉ đặt câu gốc cạnh câu của người học.
    Beside {
        span: Range<usize>,
        source: Cited,
    },
    Headline(Headline),
    /// Câu nối ý "Vì sao…?" sau "Đúng với đoạn này.".
    LinkQuestion(Guided),
    /// Trang chưa đọc cũng nói về điều này.
    AlsoUnread(Vec<SourceRef>),
    Done(Outcome),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Answered,
    /// Lần thử cuối của Hỏi đã được đối chiếu.
    Stopped(Stop),
    /// Lời gần như chép nguyên văn, chưa gọi model: "Thử nói bằng lời của bạn".
    Copied,
    /// Model không phán được với cấu hình này: người học tự so.
    SideBySide,
    /// Phản đối không đưa ra được căn cứ mới trong nguồn: giữ nhãn cũ.
    Kept,
    /// Phạm vi tóm tắt quá dài: chỉ có dàn ý.
    TooLong,
    /// Không có gì qua được kiểm: hiện đoạn liên quan để tự đọc.
    Unsure,
    /// Phiên đã có lượt mới hơn: kết quả này không được ghi vào phiên.
    Superseded,
    /// Nút không có ở trạng thái này, hoặc chưa viết gì.
    NotAllowed,
    Failed(AiError),
}

/// Trạng thái một phiên. Lượt chạy trên bản chụp và chỉ ghi lại khi xong, nên hủy giữa chừng không để
/// lại gì; lượt cũ xong muộn hơn lượt mới thì không ghi đè được.
struct Shared<T>(Arc<Mutex<(u64, T)>>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Clone> Shared<T> {
    fn new(value: T) -> Self {
        Self(Arc::new(Mutex::new((0, value))))
    }
    /// Mở lượt mới, lượt đang chạy thành lượt cũ. `None` khi thao tác không hợp lệ: lượt cũ không bị đụng tới.
    fn begin(&self, allowed: impl FnOnce(&T) -> bool) -> Option<(u64, T)> {
        let mut inner = self.0.lock().unwrap();
        if !allowed(&inner.1) {
            return None;
        }
        inner.0 += 1;
        Some(inner.clone())
    }
    #[must_use]
    fn commit(&self, turn: u64, value: T) -> bool {
        let mut inner = self.0.lock().unwrap();
        let current = inner.0 == turn;
        if current {
            inner.1 = value;
        }
        current
    }
    fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.0.lock().unwrap().1)
    }
}

#[derive(Clone)]
pub struct Tutor {
    llm: Arc<dyn LlmBackend>,
    /// `paraphrase_judge` của model đang dùng. Tắt thì Kiểm tra ý hiểu chỉ đặt hai câu cạnh nhau.
    judges: bool,
    /// Từ khóa hai ngôn ngữ đã sinh, theo câu hỏi, trong phiên này.
    keywords: Arc<Mutex<HashMap<String, Vec<String>>>>,
}

impl Tutor {
    pub fn new(llm: Arc<dyn LlmBackend>, paraphrase_judge: bool) -> Self {
        Self {
            llm,
            judges: paraphrase_judge,
            keywords: Arc::default(),
        }
    }

    /// Gọi model và phát từng khóa của JSON ngay khi khóa đó đóng. Thiếu khóa bắt buộc hoặc rớt mạng
    /// thì gọi lại đúng một lần với seed khác, chỉ lấy các khóa còn thiếu.
    /// Hết hai lần mà vẫn thiếu thì stream dừng ở đó; `Err` chỉ dành cho AI không dùng được.
    fn members(
        &self,
        req: GenRequest,
    ) -> impl Stream<Item = Result<(String, Value), AiError>> + Send + 'static {
        let llm = self.llm.clone();
        stream! {
            let required = req.schema()["required"].as_array().cloned().unwrap_or_default();
            let mut missing: Vec<String> = required.iter().filter_map(|k| Some(k.as_str()?.to_owned())).collect();
            let seed = req.seed();
            for (attempt, seed) in [seed, seed + 100].into_iter().enumerate() {
                let mut chunks = match llm.generate(req.clone().with_seed(seed)).await {
                    Ok(c) => c,
                    Err(AiError::Transport(_)) if attempt == 0 => continue,
                    Err(e) => {
                        yield Err(e);
                        return;
                    }
                };
                let mut parser = Members::default();
                while let Some(chunk) = chunks.next().await {
                    match chunk {
                        Ok(Chunk::Text(t)) => {
                            for (k, v) in parser.push(t.as_raw()) {
                                if let Some(i) = missing.iter().position(|m| *m == k) {
                                    missing.remove(i);
                                    yield Ok((k, v));
                                }
                            }
                        }
                        Ok(Chunk::Done { .. }) => {}
                        Err(AiError::Transport(_)) if attempt == 0 => break,
                        Err(e) => {
                            yield Err(e);
                            return;
                        }
                    }
                }
                if missing.is_empty() {
                    return;
                }
            }
        }
    }

    /// Như [`Self::members`] nhưng gom lại. `None` khi vẫn thiếu khóa sau hai lần gọi.
    async fn call(&self, req: GenRequest) -> Result<Option<Value>, AiError> {
        let wanted = req.schema()["required"].as_array().map_or(0, Vec::len);
        let mut out = Map::new();
        let mut members = Box::pin(self.members(req));
        while let Some(member) = members.next().await {
            let (k, v) = member?;
            out.insert(k, v);
        }
        Ok((out.len() == wanted).then_some(Value::Object(out)))
    }
}
