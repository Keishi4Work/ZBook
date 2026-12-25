//! Model giả: trả lời soạn sẵn theo từng thao tác, ghi lại mọi yêu cầu đã nhận.

use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;
use futures::{StreamExt, stream};

use crate::backend::{
    AiError, Chunk, ChunkStream, GenRequest, LlmBackend, Op, RawModelText, Readiness,
};

/// `None`: không bao giờ trả lời.
type Reply = Result<Option<String>, AiError>;

#[derive(Default)]
pub struct Scripted {
    replies: Mutex<VecDeque<(Op, Reply)>>,
    seen: Mutex<Vec<GenRequest>>,
}

impl Scripted {
    pub fn new(replies: impl IntoIterator<Item = (Op, &'static str)>) -> Self {
        let replies = replies
            .into_iter()
            .map(|(op, text)| (op, Ok(Some(text.to_owned()))))
            .collect();
        Self {
            replies: Mutex::new(replies),
            seen: Mutex::default(),
        }
    }

    pub fn then_fail(self, op: Op, error: AiError) -> Self {
        self.replies.lock().unwrap().push_back((op, Err(error)));
        self
    }

    pub fn then_hang(self, op: Op) -> Self {
        self.replies.lock().unwrap().push_back((op, Ok(None)));
        self
    }

    pub fn requests(&self) -> Vec<GenRequest> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait]
impl LlmBackend for Scripted {
    async fn ensure_ready(&self) -> Result<Readiness, AiError> {
        Ok(Readiness {
            model_id: "scripted".into(),
            rung: 0,
            slower: false,
        })
    }

    /// Lấy câu trả lời kế tiếp soạn cho đúng thao tác này. Hết thì lỗi, để test lộ ra lượt gọi thừa.
    async fn generate(&self, req: GenRequest) -> Result<ChunkStream, AiError> {
        let op = req.op();
        self.seen.lock().unwrap().push(req);
        let mut replies = self.replies.lock().unwrap();
        let at = replies.iter().position(|(o, _)| *o == op);
        let text = match at.and_then(|i| replies.remove(i)) {
            Some((_, reply)) => match reply? {
                Some(text) => text,
                None => return Ok(stream::pending().boxed()),
            },
            None => {
                return Err(AiError::Rejected(format!(
                    "không có câu trả lời soạn sẵn cho {op:?}"
                )));
            }
        };
        let done = Chunk::Done {
            truncated: false,
            timings: None,
        };
        Ok(stream::iter([Ok(Chunk::Text(RawModelText::new(text))), Ok(done)]).boxed())
    }
}
