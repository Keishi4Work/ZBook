//! Vòng đời `LlamaServer` với một tiến trình `llama-server` giả. Test poll bằng
//! `futures::executor`, không nằm trong Tokio, giống GPUI trong app.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::{Duration, Instant},
};

use futures::{StreamExt, executor::block_on};
use serde_json::{Value, json};
use zbook_ai::{
    backend::{AiError, Chunk, GenRequest, LlmBackend, Op, Reason},
    model,
    server::{Limits, LlamaServer, LoadedModel, Remembered, ServerConfig, ServerState},
};

struct Bench {
    server: LlamaServer,
    model: PathBuf,
}

/// Luồng `net` riêng với Tokio `current_thread`, như app.
fn net_thread() -> tokio::runtime::Handle {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        tx.send(rt.handle().clone()).unwrap();
        rt.block_on(std::future::pending::<()>());
    });
    rx.recv().unwrap()
}

fn config(script: Value, idle: Duration) -> (ServerConfig, PathBuf) {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "zbook-ai-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let model = dir.join("model.gguf");
    std::fs::write(&model, script.to_string()).unwrap();
    let config = ServerConfig {
        binary: env!("CARGO_BIN_EXE_fake-llama-server").into(),
        model: Some(LoadedModel {
            profile: model::find("bonsai2-9b-q2_0").unwrap().clone(),
            path: model.clone(),
        }),
        enabled: true,
        remembered: Remembered::default(),
        limits: Limits {
            health_every: Duration::from_millis(10),
            start_timeout: Duration::from_secs(5),
            idle,
            ..Limits::default()
        },
        log_dir: Some(dir),
    };
    (config, model)
}

impl Bench {
    fn new(script: Value) -> Self {
        Self::with_idle(script, Duration::from_secs(60))
    }

    fn with_idle(script: Value, idle: Duration) -> Self {
        let (config, model) = config(script, idle);
        Self {
            server: LlamaServer::new(config, net_thread()),
            model,
        }
    }

    fn state(&self) -> ServerState {
        self.server.status().borrow().state
    }

    fn log(&self) -> Vec<String> {
        let mut path = self.model.clone().into_os_string();
        path.push(".log");
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn starts(&self) -> usize {
        self.log().iter().filter(|l| l.starts_with("start")).count()
    }

    fn ask(&self, user: &str) -> Result<String, AiError> {
        let mut text = String::new();
        block_on(async {
            let mut stream = self.server.generate(request(user)).await?;
            while let Some(chunk) = stream.next().await {
                match chunk? {
                    Chunk::Text(t) => text.push_str(t.as_raw()),
                    Chunk::Done { truncated, timings } => {
                        assert!(!truncated);
                        assert_eq!(timings.unwrap().predicted_tokens, 20);
                        return Ok(text);
                    }
                }
            }
            panic!("stream hết mà không có Done")
        })
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        block_on(self.server.shutdown());
        let _ = std::fs::remove_dir_all(self.model.parent().unwrap());
    }
}

fn request(user: &str) -> GenRequest {
    GenRequest::without_passages(Op::Keywords, user.into(), json!({"type": "object"}), 64)
}

fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ok() {
        assert!(Instant::now() < deadline, "chờ quá lâu: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

const ANSWER: &str = "{\"câu\":\"Vì sao đạo hàm bằng không?\"}";

#[test]
fn starts_on_first_use_and_stays_up() {
    let b = Bench::new(json!({}));
    assert_eq!((b.state(), b.starts()), (ServerState::Stopped, 0));
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
    let ready = block_on(b.server.ensure_ready()).unwrap();
    assert_eq!(
        (ready.model_id.as_str(), ready.rung, ready.slower),
        ("bonsai2-9b-q2_0", 0, false)
    );
    assert_eq!(b.starts(), 1);
    assert!(
        b.log()[0].ends_with("device=Vulkan1 ngl=33 ctx=16384"),
        "{:?}",
        b.log()
    );
    wait_until("về Ready", || b.state() == ServerState::Ready { rung: 0 });
    let remembered = b.server.status().borrow().remembered.clone();
    assert_eq!(
        remembered.device.as_deref(),
        Some("NVIDIA GeForce GTX 1650")
    );
    assert_eq!(
        (remembered.rung, remembered.speed[0]),
        (Some(0), Some(40.0))
    );
}

#[test]
fn falls_to_next_rung_when_start_fails() {
    // Bậc 0 và 1 của Bonsai cùng 33 lớp, bậc 2 là 24.
    let b = Bench::new(json!({"fail_ngl": [33]}));
    let ready = block_on(b.server.ensure_ready()).unwrap();
    assert_eq!((ready.rung, ready.slower, b.starts()), (2, true, 3));
    let status = b.server.status().borrow().clone();
    assert!(status.slower);
    assert_eq!(status.remembered.rung, Some(2));
}

#[test]
fn fails_when_no_rung_starts_then_retry() {
    let b = Bench::new(json!({"fail_ngl": [33, 24, 0]}));
    assert!(matches!(
        b.ask("hỏi"),
        Err(AiError::Unavailable(Reason::Failed))
    ));
    assert_eq!(b.starts(), 4);
    assert!(b.log()[3].contains("device=none ngl=0"));
    assert!(matches!(
        b.ask("hỏi"),
        Err(AiError::Unavailable(Reason::Failed))
    ));
    assert_eq!(b.starts(), 4, "Failed thì không tự thử lại");
    std::fs::write(&b.model, "{}").unwrap();
    b.server.retry();
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
}

#[test]
fn death_before_first_chunk_reruns_once() {
    let b = Bench::new(json!({"die": ["before", "no"]}));
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
    assert_eq!(b.starts(), 2);
}

#[test]
fn death_after_first_chunk_is_reported_not_repeated() {
    let b = Bench::new(json!({"die": ["middle", "no"]}));
    assert!(matches!(b.ask("hỏi"), Err(AiError::Transport(_))));
    assert_eq!((b.starts(), b.state()), (1, ServerState::Stopped));
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
}

#[test]
fn too_many_deaths_end_in_failed() {
    let b = Bench::new(json!({"die": ["before", "before", "before", "no"]}));
    assert!(matches!(b.ask("hỏi"), Err(AiError::Transport(_))));
    assert_eq!(b.starts(), 2);
    assert!(matches!(
        b.ask("hỏi"),
        Err(AiError::Unavailable(Reason::Failed))
    ));
    assert_eq!((b.starts(), b.state()), (3, ServerState::Failed));
    b.server.retry();
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
}

#[test]
fn dropping_the_stream_disconnects() {
    let b = Bench::new(json!({}));
    let mut stream = block_on(b.server.generate(request("mãi mãi"))).unwrap();
    assert!(matches!(block_on(stream.next()), Some(Ok(Chunk::Text(_)))));
    assert_eq!(b.state(), ServerState::Busy { rung: 0 });
    drop(stream);
    wait_until("server thấy ngắt", || {
        b.log().iter().any(|l| l == "disconnect")
    });
    wait_until("về Ready", || b.state() == ServerState::Ready { rung: 0 });
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
    assert_eq!(b.starts(), 1);
}

#[test]
fn idle_stops_the_process_and_next_use_restarts() {
    let b = Bench::with_idle(json!({}), Duration::from_millis(150));
    b.ask("hỏi").unwrap();
    wait_until("dừng vì rảnh", || b.state() == ServerState::Stopped);
    let pid = pid(&b.log()[0]);
    wait_until("tiến trình thoát", || !alive(pid));
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
    assert_eq!(b.starts(), 2);
}

#[test]
fn slow_turns_move_down_and_restart() {
    let (mut config, model) = config(json!({"speed": [10.0, 30.0]}), Duration::from_secs(60));
    config.remembered.speed = vec![Some(40.0)];
    let b = Bench {
        server: LlamaServer::new(config, net_thread()),
        model,
    };
    for _ in 0..3 {
        b.ask("hỏi").unwrap();
    }
    wait_until("chạy ở bậc 1", || {
        b.state() == ServerState::Ready { rung: 1 }
    });
    assert!(b.log().last().unwrap().ends_with("ngl=33 ctx=8192"));
}

#[test]
fn refusal_keeps_the_server() {
    let b = Bench::new(json!({}));
    assert!(matches!(b.ask("quá dài"), Err(AiError::Rejected(m)) if m == "vượt context"));
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
    assert_eq!(b.starts(), 1);
}

#[test]
fn turning_off_stops_a_running_turn() {
    let b = Bench::new(json!({}));
    let mut stream = block_on(b.server.generate(request("mãi mãi"))).unwrap();
    b.server.set_enabled(false);
    let end = block_on(async {
        loop {
            match stream.next().await {
                Some(Ok(_)) => {}
                other => break other,
            }
        }
    });
    assert!(
        matches!(end, Some(Err(AiError::Unavailable(Reason::TurnedOff)))),
        "{end:?}"
    );
    assert!(matches!(
        b.ask("hỏi"),
        Err(AiError::Unavailable(Reason::TurnedOff))
    ));
    b.server.set_enabled(true);
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);
}

#[test]
fn missing_model_or_binary() {
    let b = Bench::new(json!({}));
    std::fs::remove_file(&b.model).unwrap();
    assert!(matches!(
        b.ask("hỏi"),
        Err(AiError::Unavailable(Reason::NoModel))
    ));
    std::fs::write(&b.model, "{}").unwrap();
    assert_eq!(b.ask("hỏi").unwrap(), ANSWER);

    let (mut config, model) = config(json!({}), Duration::from_secs(60));
    config.binary = "/khong/co/llama-server".into();
    let b = Bench {
        server: LlamaServer::new(config, net_thread()),
        model,
    };
    assert!(matches!(
        b.ask("hỏi"),
        Err(AiError::Unavailable(Reason::Failed))
    ));
}

fn pid(start_line: &str) -> u32 {
    start_line
        .split("pid=")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

#[cfg(target_os = "linux")]
fn alive(pid: u32) -> bool {
    PathBuf::from(format!("/proc/{pid}")).exists()
}

#[cfg(not(target_os = "linux"))]
fn alive(_: u32) -> bool {
    false
}

/// App bị giết thì `Drop` không chạy. Mô phỏng: quên runtime rồi cho luồng cha thoát.
#[cfg(target_os = "linux")]
#[test]
fn no_orphan_when_the_parent_vanishes() {
    let (config, model) = config(json!({}), Duration::from_secs(60));
    thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let server = LlamaServer::new(config, rt.handle().clone());
        rt.block_on(server.ensure_ready()).unwrap();
        std::mem::forget((server, rt));
    })
    .join()
    .unwrap();
    let log = std::fs::read_to_string(format!("{}.log", model.display())).unwrap();
    let pid = pid(&log);
    // Không ai thu xác nên tiến trình có thể còn là zombie.
    wait_until("con bị giết theo", || {
        std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |s| {
            s.rsplit(')').next().unwrap().trim_start().starts_with('Z')
        })
    });
    let _ = std::fs::remove_dir_all(model.parent().unwrap());
}
