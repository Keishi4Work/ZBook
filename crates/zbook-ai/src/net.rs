//! Nói chuyện với `llama-server`. Chỉ nối tới `127.0.0.1`: [`Endpoint`] không nhận địa chỉ.
//! Nơi duy nhất nối ra ngoài máy là [`download`](crate::download).

use std::{
    collections::VecDeque,
    net::{Ipv4Addr, SocketAddrV4},
};

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{Method, Request, Response, StatusCode, body::Incoming, client::conn::http1, header};
use hyper_util::rt::TokioIo;
use serde_json::Value;
use tokio::{
    net::{TcpSocket, TcpStream},
    task::JoinHandle,
};

use crate::backend::Timings;

const MAX_ERROR_BODY: usize = 64 * 1024;

/// Hủy task khi bị drop.
pub(crate) struct AbortOnDrop<T>(pub JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum NetError {
    /// Không nối được hoặc đứt giữa chừng.
    #[error("{0}")]
    Broken(String),
    /// Server còn sống và trả lỗi cho lượt này.
    #[error("{0}")]
    Refused(String),
}

impl From<hyper::Error> for NetError {
    fn from(e: hyper::Error) -> Self {
        Self::Broken(e.to_string())
    }
}

/// Giữ thử một cổng rồi nhả, không `listen`: nếu luồng khác fork đúng lúc này, bản sao socket
/// trong tiến trình con không chặn `llama-server` mở cổng. 0 là để hệ điều hành chọn.
fn try_port(port: u16) -> std::io::Result<u16> {
    let socket = TcpSocket::new_v4()?;
    // Trên Windows cờ này lại cho phép chiếm cổng đang có người nghe.
    #[cfg(unix)]
    socket.set_reuseaddr(true)?;
    socket.bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port).into())?;
    Ok(socket.local_addr()?.port())
}

pub(crate) fn free_port() -> std::io::Result<u16> {
    try_port(0)
}

pub(crate) fn port_is_free(port: u16) -> bool {
    try_port(port).is_ok()
}

#[derive(Clone)]
pub(crate) struct Endpoint {
    port: u16,
    key: String,
}

impl Endpoint {
    pub fn new(port: u16, key: String) -> Self {
        Self { port, key }
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Vec<u8>,
    ) -> Result<(Response<Incoming>, AbortOnDrop<()>), NetError> {
        let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.port);
        let tcp = TcpStream::connect(addr)
            .await
            .map_err(|e| NetError::Broken(e.to_string()))?;
        let _ = tcp.set_nodelay(true);
        let (mut sender, conn) = http1::handshake(TokioIo::new(tcp)).await?;
        // Task này giữ socket: drop nó là đóng kết nối, server ngừng sinh.
        let conn = AbortOnDrop(tokio::spawn(async move {
            let _ = conn.await;
        }));
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, addr.to_string())
            .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Full::new(Bytes::from(body)))
            .map_err(|e| NetError::Broken(e.to_string()))?;
        Ok((sender.send_request(req).await?, conn))
    }

    /// `/health` trả 503 khi đang nạp model. Nó không kiểm khóa, nên hỏi thêm một đường có kiểm:
    /// cổng có thể vừa bị `llama-server` của chương trình khác lấy mất.
    pub async fn healthy(&self) -> bool {
        self.get_ok("/health").await && self.get_ok("/v1/models").await
    }

    async fn get_ok(&self, path: &str) -> bool {
        let sent = self.send(Method::GET, path, Vec::new()).await;
        matches!(sent, Ok((r, _)) if r.status() == StatusCode::OK)
    }

    pub async fn chat(&self, body: &Value) -> Result<ChatStream, NetError> {
        let (resp, conn) = self
            .send(
                Method::POST,
                "/v1/chat/completions",
                body.to_string().into_bytes(),
            )
            .await?;
        let status = resp.status();
        if status != StatusCode::OK {
            let bytes = Limited::new(resp.into_body(), MAX_ERROR_BODY)
                .collect()
                .await;
            let bytes = bytes.map(|b| b.to_bytes()).unwrap_or_default();
            let json: Value = serde_json::from_slice(&bytes).unwrap_or_default();
            return Err(NetError::Refused(
                error_message(&json["error"]).unwrap_or_else(|| status.to_string()),
            ));
        }
        Ok(ChatStream {
            body: resp.into_body(),
            sse: SseReader::default(),
            ready: VecDeque::new(),
            end: End::default(),
            _conn: conn,
        })
    }
}

fn error_message(error: &Value) -> Option<String> {
    error["message"]
        .as_str()
        .or(error.as_str())
        .map(str::to_owned)
}

#[derive(Debug, Default)]
pub(crate) struct End {
    pub truncated: bool,
    pub timings: Option<Timings>,
    finished: bool,
}

#[derive(Debug)]
pub(crate) enum Delta {
    /// Server vẫn đang đọc prompt.
    Reading,
    Text(String),
    End(End),
}

pub(crate) struct ChatStream {
    body: Incoming,
    sse: SseReader,
    ready: VecDeque<String>,
    end: End,
    _conn: AbortOnDrop<()>,
}

impl ChatStream {
    /// Không gọi lại sau khi đã trả `End` hoặc lỗi.
    pub async fn next(&mut self) -> Result<Delta, NetError> {
        loop {
            while let Some(data) = self.ready.pop_front() {
                if data == "[DONE]" {
                    return Ok(Delta::End(std::mem::take(&mut self.end)));
                }
                if let Some(delta) = read_event(&data, &mut self.end)? {
                    return Ok(delta);
                }
            }
            match self.body.frame().await {
                Some(frame) => {
                    if let Some(bytes) = frame?.data_ref() {
                        self.sse.push(bytes, &mut self.ready);
                    }
                }
                None if self.end.finished => return Ok(Delta::End(std::mem::take(&mut self.end))),
                None => return Err(NetError::Broken("server đóng kết nối giữa lượt".into())),
            }
        }
    }
}

/// Một mảnh `chat.completion.chunk`. `reasoning_content` bị bỏ qua có chủ ý.
fn read_event(data: &str, end: &mut End) -> Result<Option<Delta>, NetError> {
    let json: Value =
        serde_json::from_str(data).map_err(|e| NetError::Broken(format!("mảnh SSE hỏng: {e}")))?;
    if let Some(error) = json.get("error") {
        return Err(NetError::Refused(
            error_message(error).unwrap_or_else(|| error.to_string()),
        ));
    }
    if let Some(t) = json.get("timings") {
        let count = |k: &str| {
            t[k].as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0)
        };
        let speed = |k: &str| t[k].as_f64().unwrap_or(0.0);
        end.timings = Some(Timings {
            prompt_tokens: count("prompt_n"),
            prompt_per_second: speed("prompt_per_second"),
            predicted_tokens: count("predicted_n"),
            predicted_per_second: speed("predicted_per_second"),
        });
    }
    let choice = &json["choices"][0];
    if let Some(reason) = choice["finish_reason"].as_str() {
        end.finished = true;
        end.truncated = reason == "length";
    }
    let text = choice["delta"]["content"]
        .as_str()
        .filter(|s| !s.is_empty());
    let reading = || json.get("prompt_progress").map(|_| Delta::Reading);
    Ok(text
        .map(|text| Delta::Text(text.to_owned()))
        .or_else(reading))
}

/// Gom byte tới hết dòng rồi mới giải mã, nên mảnh mạng cắt giữa ký tự không làm hỏng chữ.
#[derive(Default)]
struct SseReader {
    line: Vec<u8>,
    data: Vec<u8>,
}

impl SseReader {
    fn push(&mut self, bytes: &[u8], out: &mut VecDeque<String>) {
        for &b in bytes {
            if b != b'\n' {
                self.line.push(b);
                continue;
            }
            let line = std::mem::take(&mut self.line);
            let line = line.strip_suffix(b"\r").unwrap_or(&line);
            if line.is_empty() {
                if !self.data.is_empty() {
                    let data = std::mem::take(&mut self.data);
                    out.push_back(String::from_utf8_lossy(&data).into_owned());
                }
            } else if let Some(rest) = line.strip_prefix(b"data:") {
                if !self.data.is_empty() {
                    self.data.push(b'\n');
                }
                self.data
                    .extend_from_slice(rest.strip_prefix(b" ").unwrap_or(rest));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_survives_every_cut() {
        let raw = "data: {\"a\":\"nghĩa của đạo hàm\"}\r\n\r\n: ping\n\ndata: một\ndata: hai\n\ndata: [DONE]\n\n".as_bytes();
        let want = ["{\"a\":\"nghĩa của đạo hàm\"}", "một\nhai", "[DONE]"];
        for size in 1..raw.len() {
            let (mut sse, mut out) = (SseReader::default(), VecDeque::new());
            for part in raw.chunks(size) {
                sse.push(part, &mut out);
            }
            assert_eq!(out, want, "cắt mỗi {size} byte");
        }
    }

    #[test]
    fn last_event_carries_timings_and_truncation() {
        let mut end = End::default();
        let text = read_event(
            r#"{"choices":[{"finish_reason":null,"delta":{"content":"chữ"}}]}"#,
            &mut end,
        )
        .unwrap();
        assert!(matches!(text, Some(Delta::Text(t)) if t == "chữ"));
        assert!(!end.finished);
        let last = r#"{"choices":[{"finish_reason":"length","delta":{}}],
            "timings":{"cache_n":300,"prompt_n":12,"prompt_per_second":80.5,"predicted_n":40,"predicted_per_second":21.0}}"#;
        assert!(read_event(last, &mut end).unwrap().is_none());
        assert!(end.finished && end.truncated);
        let t = end.timings.unwrap();
        assert_eq!(
            (t.prompt_tokens, t.predicted_tokens, t.predicted_per_second),
            (12, 40, 21.0)
        );
    }

    #[test]
    fn reading_the_prompt_is_a_sign_of_life() {
        let event = r#"{"choices":[{"finish_reason":null,"delta":{"role":"assistant","content":null}}],
            "prompt_progress":{"total":900,"cache":0,"processed":512,"time_ms":51200}}"#;
        let got = read_event(event, &mut End::default()).unwrap();
        assert!(matches!(got, Some(Delta::Reading)));
    }

    #[test]
    fn error_event_is_a_refusal() {
        let got = read_event(
            r#"{"error":{"code":500,"message":"hết context"}}"#,
            &mut End::default(),
        );
        assert!(matches!(got, Err(NetError::Refused(m)) if m == "hết context"));
    }
}
