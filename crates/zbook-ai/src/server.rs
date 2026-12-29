//! Vòng đời `llama-server` (`docs/07` mục 9.1, 9.2).
//!
//! [`Machine`] quyết định mọi thứ và không đụng I/O. [`LlamaServer`] thực hiện quyết định đó
//! trên luồng `net`; người gọi được poll từ executor nào cũng được.

use std::{
    collections::VecDeque,
    io::Read,
    path::{Path, PathBuf},
    pin::Pin,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    task::{Context, Poll},
    time::{Duration, Instant},
};

use async_trait::async_trait;
use futures::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot, watch},
    time::{sleep, timeout},
};

use zbook_platform::proc::{self, Priority};

use crate::{
    backend::{
        AiError, Chunk, ChunkStream, GenRequest, LlmBackend, RawModelText, Readiness, Reason,
        Timings,
    },
    model::{ModelProfile, Rung},
    net::{AbortOnDrop, ChatStream, Delta, Endpoint, NetError, free_port, port_is_free},
};

/// Lượt ngắn hơn mức này cho tốc độ quá nhiễu, không dùng để xét xuống bậc.
const MIN_TOKENS_FOR_SPEED: u32 = 16;
const SLOW_TURNS: u8 = 3;
/// Nhịp xem tiến trình con đã thoát chưa. Lượt đang chạy thấy đứt kết nối ngay, không chờ nhịp này.
const EXIT_POLL: Duration = Duration::from_millis(100);
/// Số token đọc mỗi lượt, bằng `ubatch` mặc định nên không chậm đi. Mặc định của `batch` là 2.048: CPU chậm đọc hết
/// ngần ấy mất vài phút mà không báo gì.
const BATCH: &str = "512";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerState {
    /// Người dùng tắt AI.
    Off,
    NoModel,
    /// Chỉ là trạng thái để giao diện hiện; phần tải chưa có.
    Downloading,
    Stopped,
    Starting {
        rung: usize,
    },
    Ready {
        rung: usize,
    },
    Busy {
        rung: usize,
    },
    Failed,
}

/// Thứ cần nhớ giữa các lần mở app, theo từng model. App tự lưu.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Remembered {
    /// Tên GPU, không phải `Vulkan0`: số thứ tự có thể đổi sau khi khởi động máy.
    pub device: Option<String>,
    /// Bậc chạy được gần nhất.
    pub rung: Option<usize>,
    /// Token mỗi giây tốt nhất đã đo ở từng bậc.
    pub speed: Vec<Option<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ServerStatus {
    pub state: ServerState,
    /// Đang ở dưới bậc 0: giao diện báo "Sẽ chậm hơn".
    pub slower: bool,
    pub remembered: Remembered,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub health_every: Duration,
    pub start_timeout: Duration,
    pub idle: Duration,
    /// Im lặng trước chữ đầu tiên. Đọc prompt lâu mấy cũng được: cứ xong [`BATCH`] token là server báo một lần.
    pub first_chunk: Duration,
    /// Im lặng giữa hai mảnh. Quá hạn thì coi server là treo và tắt nó.
    pub next_chunk: Duration,
    pub max_restarts: usize,
    pub restart_window: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            health_every: Duration::from_millis(200),
            // Đọc 6 GB từ ổ cứng quay, hoặc ổ đang bận, mất hơn một phút
            start_timeout: Duration::from_secs(180),
            idle: Duration::from_secs(600),
            first_chunk: Duration::from_secs(300),
            next_chunk: Duration::from_secs(60),
            max_restarts: 2,
            restart_window: Duration::from_secs(600),
        }
    }
}

/// `run` là số thứ tự tiến trình: sự kiện tới muộn của tiến trình cũ bị bỏ qua.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    TurnOff,
    TurnOn,
    ModelSet,
    ModelGone,
    Downloading,
    Retry,
    Start {
        gpu: bool,
    },
    Healthy {
        run: u64,
    },
    /// Tiến trình thoát hoặc không trả lời lúc khởi động: thử bậc dưới.
    StartFailed {
        run: u64,
    },
    /// Không chạy được file `llama-server`: xuống bậc cũng vô ích.
    CannotRun {
        run: u64,
    },
    /// Bị tắt hay đổi model giữa lúc khởi động: không phải lỗi của bậc.
    Halted {
        run: u64,
    },
    Begin {
        run: u64,
    },
    End {
        run: u64,
        speed: Option<f64>,
    },
    Died {
        run: u64,
    },
    IdleCheck {
        run: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    None,
    Spawn {
        run: u64,
        rung: usize,
    },
    /// Chấp nhận lượt gọi mới.
    Accept,
    Stop,
    /// Dừng rồi khởi động ngay ở bậc dưới.
    Downshift,
}

#[derive(Debug)]
struct Machine {
    state: ServerState,
    /// Số bậc của model hiện tại; 0 là chưa có model.
    rungs: usize,
    rung: usize,
    /// Đang ở bậc CPU chỉ vì không thấy GPU: không nhớ bậc này.
    no_gpu: bool,
    every_rung_failed: bool,
    run: u64,
    active: u32,
    last_activity: Instant,
    /// Người dùng đang ở trong app và muốn AI sẵn sàng: rảnh cũng không tắt.
    kept: bool,
    deaths: VecDeque<Instant>,
    slow_turns: u8,
    remembered: Remembered,
    limits: Limits,
}

impl Machine {
    fn new(rungs: usize, remembered: Remembered, limits: Limits, now: Instant) -> Self {
        let mut machine = Self {
            state: ServerState::NoModel,
            rungs: 0,
            rung: 0,
            no_gpu: false,
            every_rung_failed: false,
            run: 0,
            active: 0,
            last_activity: now,
            kept: false,
            deaths: VecDeque::new(),
            slow_turns: 0,
            remembered: Remembered::default(),
            limits,
        };
        machine.set_model(rungs, remembered);
        machine.on(Event::ModelSet, now);
        machine
    }

    fn set_model(&mut self, rungs: usize, mut remembered: Remembered) {
        remembered.speed.resize(rungs, None);
        self.rungs = rungs;
        self.rung = remembered.rung.unwrap_or(0).min(rungs.saturating_sub(1));
        self.remembered = remembered;
    }

    fn status(&self) -> ServerStatus {
        let slower = match self.state {
            ServerState::Starting { rung }
            | ServerState::Ready { rung }
            | ServerState::Busy { rung } => rung > 0,
            _ => false,
        };
        ServerStatus {
            state: self.state,
            slower,
            remembered: self.remembered.clone(),
        }
    }

    fn is_live(&self, run: u64) -> bool {
        run == self.run
            && matches!(
                self.state,
                ServerState::Ready { .. } | ServerState::Busy { .. }
            )
    }

    fn is_starting(&self, run: u64) -> bool {
        run == self.run && matches!(self.state, ServerState::Starting { .. })
    }

    /// Bỏ tiến trình hiện tại; mọi sự kiện còn lại của nó thành cũ.
    fn leave(&mut self, state: ServerState) {
        self.state = state;
        self.run += 1;
        self.active = 0;
        self.slow_turns = 0;
    }

    fn resting(&self) -> ServerState {
        if self.rungs == 0 {
            ServerState::NoModel
        } else {
            ServerState::Stopped
        }
    }

    fn spawn(&mut self) -> Action {
        let rung = if self.no_gpu {
            self.rungs - 1
        } else {
            self.rung
        };
        self.leave(ServerState::Starting { rung });
        Action::Spawn {
            run: self.run,
            rung,
        }
    }

    fn on(&mut self, event: Event, now: Instant) -> Action {
        match event {
            Event::TurnOff => {
                self.leave(ServerState::Off);
                return Action::Stop;
            }
            Event::TurnOn if self.state == ServerState::Off => self.leave(self.resting()),
            Event::ModelSet => {
                self.deaths.clear();
                self.every_rung_failed = false;
                if self.state != ServerState::Off {
                    self.leave(self.resting());
                }
                return Action::Stop;
            }
            Event::ModelGone if self.state != ServerState::Off => {
                self.leave(ServerState::NoModel);
                return Action::Stop;
            }
            Event::Downloading if self.state == ServerState::NoModel => {
                self.state = ServerState::Downloading
            }
            Event::Retry if self.state == ServerState::Failed => {
                self.deaths.clear();
                if std::mem::take(&mut self.every_rung_failed) {
                    self.rung = 0;
                }
                self.leave(self.resting());
            }
            // `NoModel` cũng thử lại: file có thể nằm trên ổ vừa cắm lại.
            Event::Start { gpu }
                if self.rungs > 0
                    && matches!(self.state, ServerState::Stopped | ServerState::NoModel) =>
            {
                self.no_gpu = !gpu;
                return self.spawn();
            }
            Event::Healthy { run } if self.is_starting(run) => {
                if let ServerState::Starting { rung } = self.state {
                    self.state = ServerState::Ready { rung };
                }
                self.last_activity = now;
                if !self.no_gpu {
                    self.remembered.rung = Some(self.rung);
                }
                return Action::Accept;
            }
            Event::StartFailed { run } if self.is_starting(run) => {
                if !self.no_gpu && self.rung + 1 < self.rungs {
                    self.rung += 1;
                    return self.spawn();
                }
                self.every_rung_failed = true;
                self.leave(ServerState::Failed);
            }
            Event::CannotRun { run } if self.is_starting(run) => self.leave(ServerState::Failed),
            Event::Halted { run } if self.is_starting(run) => self.leave(self.resting()),
            Event::Begin { run } if self.is_live(run) => {
                self.active += 1;
                self.last_activity = now;
                if let ServerState::Ready { rung } = self.state {
                    self.state = ServerState::Busy { rung };
                }
                return Action::Accept;
            }
            Event::End { run, speed } if self.is_live(run) => {
                self.active = self.active.saturating_sub(1);
                self.last_activity = now;
                self.note_speed(speed);
                if self.active == 0 {
                    if let ServerState::Busy { rung } = self.state {
                        self.state = ServerState::Ready { rung };
                    }
                    if self.slow_turns >= SLOW_TURNS && self.rung + 1 < self.rungs {
                        self.rung += 1;
                        self.leave(ServerState::Stopped);
                        return Action::Downshift;
                    }
                }
            }
            Event::Died { run } if self.is_live(run) => {
                while self
                    .deaths
                    .front()
                    .is_some_and(|t| now.duration_since(*t) >= self.limits.restart_window)
                {
                    self.deaths.pop_front();
                }
                self.deaths.push_back(now);
                let over = self.deaths.len() > self.limits.max_restarts;
                self.leave(if over {
                    ServerState::Failed
                } else {
                    ServerState::Stopped
                });
            }
            Event::IdleCheck { run }
                if self.is_live(run) && self.active == 0 && self.idle_left(now).is_zero() =>
            {
                self.leave(ServerState::Stopped);
                return Action::Stop;
            }
            _ => {}
        }
        Action::None
    }

    fn note_speed(&mut self, speed: Option<f64>) {
        let (Some(speed), false) = (speed, self.no_gpu) else {
            return;
        };
        let Some(best) = self.remembered.speed.get_mut(self.rung) else {
            return;
        };
        match *best {
            Some(b) if speed < b / 2.0 => self.slow_turns = self.slow_turns.saturating_add(1),
            b => {
                self.slow_turns = 0;
                *best = Some(b.map_or(speed, |b| b.max(speed)));
            }
        }
    }

    /// Thôi giữ thì hạn rảnh tính lại từ đầu.
    fn keep(&mut self, on: bool, now: Instant) {
        if std::mem::replace(&mut self.kept, on) && !on {
            self.last_activity = now;
        }
    }

    fn idle_left(&self, now: Instant) -> Duration {
        if self.active > 0 || self.kept {
            return self.limits.idle;
        }
        self.limits
            .idle
            .saturating_sub(now.duration_since(self.last_activity))
    }

    fn unavailable(&self) -> Option<Reason> {
        match self.state {
            ServerState::Off => Some(Reason::TurnedOff),
            ServerState::NoModel | ServerState::Downloading => Some(Reason::NoModel),
            ServerState::Failed => Some(Reason::Failed),
            _ => None,
        }
    }
}

/// Một dòng của `llama-server --list-devices`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuDevice {
    /// Giá trị cho `--device`, ví dụ `Vulkan0`.
    pub id: String,
    pub name: String,
    pub total_mib: u64,
    pub free_mib: u64,
}

/// Dạng dòng: `  Vulkan0: NVIDIA GeForce GTX 1650 (4096 MiB, 3900 MiB free)`.
pub fn parse_devices(output: &str) -> Vec<GpuDevice> {
    output
        .lines()
        .filter_map(|line| {
            let (id, rest) = line.strip_prefix("  ")?.split_once(": ")?;
            let (name, memory) = rest.trim_end().rsplit_once(" (")?;
            let mut sizes = memory
                .split(", ")
                .map(|m| m.split_once(" MiB")?.0.parse().ok());
            Some(GpuDevice {
                id: id.trim().to_owned(),
                name: name.to_owned(),
                total_mib: sizes.next()??,
                free_mib: sizes.next().flatten().unwrap_or(0),
            })
        })
        .collect()
}

/// Vulkan không ghi GPU rời hay tích hợp trong đầu ra, nên phải đoán theo tên. GPU tích hợp báo
/// cả RAM chung làm bộ nhớ, vì vậy chỉ so dung lượng là chọn nhầm.
fn is_integrated(name: &str) -> bool {
    let name = name.to_lowercase();
    if name.contains("nvidia") || name.contains("geforce") {
        false
    } else if name.contains("radeon") || name.contains("amd") {
        ![
            "radeon rx",
            "radeon(tm) rx",
            "radeon pro",
            "radeon(tm) pro",
            "radeon vii",
            "instinct",
        ]
        .iter()
        .any(|d| name.contains(d))
    } else if name.contains("intel") {
        // Card rời là "Arc(TM) A770", "Arc B580"; "Arc(TM) Graphics" nằm trong CPU.
        !(name.contains("arc")
            && name.split_whitespace().any(|w| {
                let mut c = w.chars();
                matches!(c.next(), Some('a' | 'b'))
                    && w.len() >= 4
                    && c.take(3).all(|c| c.is_ascii_digit())
            }))
    } else {
        false
    }
}

fn is_software(name: &str) -> bool {
    let name = name.to_lowercase();
    ["llvmpipe", "swiftshader", "basic render"]
        .iter()
        .any(|s| name.contains(s))
}

/// GPU rời nhiều VRAM nhất, kèm thứ tự của nó trong danh sách.
pub fn discrete_device(devices: &[GpuDevice]) -> Option<(usize, &GpuDevice)> {
    (devices.iter().enumerate())
        .filter(|(_, d)| !is_software(&d.name) && !is_integrated(&d.name))
        .max_by_key(|(_, d)| d.total_mib)
}

/// GPU đã nhớ nếu còn đó, không thì GPU rời nhiều VRAM nhất, cuối cùng mới tới GPU tích hợp.
pub fn pick_device<'a>(
    devices: &'a [GpuDevice],
    remembered: Option<&str>,
) -> Option<&'a GpuDevice> {
    let real = || devices.iter().filter(|d| !is_software(&d.name));
    real()
        .find(|d| Some(d.name.as_str()) == remembered)
        .or_else(|| real().max_by_key(|d| (!is_integrated(&d.name), d.total_mib)))
}

fn server_args(
    model: &Path,
    port: u16,
    rung: Rung,
    device: Option<&str>,
) -> Vec<std::ffi::OsString> {
    let port = port.to_string();
    let (ngl, ctx) = (rung.ngl.to_string(), rung.ctx.to_string());
    let device = if rung.is_cpu() {
        "none"
    } else {
        device.unwrap_or("none")
    };
    let mut args = vec!["-m".into(), model.as_os_str().to_owned()];
    #[rustfmt::skip]
    args.extend([
        "--host", "127.0.0.1", "--port", &port,
        "--device", device, "-ngl", &ngl, "-c", &ctx, "--fit", "off",
        "-np", "1", "-ctk", "f16", "-ctv", "f16", "-b", BATCH,
        "--jinja", "--no-ui", "--offline", "--cache-ram", "512",
        "--ctx-checkpoints", "8", "--checkpoint-min-step", "0",
    ].map(Into::into));
    args
}

fn chat_body(profile: &ModelProfile, req: &GenRequest) -> Value {
    let s = profile.sampling;
    let mut body = json!({
        "messages": [
            {"role": "system", "content": req.system()},
            {"role": "user", "content": req.user()},
        ],
        "stream": true,
        "return_progress": true,
        "cache_prompt": true,
        "max_tokens": req.max_tokens(),
        "seed": req.seed(),
        "temperature": s.temperature,
        "top_p": s.top_p,
        "top_k": s.top_k,
        "min_p": s.min_p,
        "chat_template_kwargs": {"enable_thinking": false},
    });
    if req.schema().is_object() {
        body["response_format"] = json!({
            "type": "json_schema",
            "json_schema": {"name": "zbook", "strict": true, "schema": req.schema()},
        });
        if profile.thinking_budget_zero {
            body["thinking_budget_tokens"] = json!(0);
        }
    }
    body
}

#[derive(Clone, Debug)]
pub struct LoadedModel {
    pub profile: ModelProfile,
    /// File đã qua [`crate::model::identify_file`].
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub binary: PathBuf,
    pub model: Option<LoadedModel>,
    pub enabled: bool,
    pub remembered: Remembered,
    pub limits: Limits,
    /// Nơi để `llama-server.<bậc>.log`, ghi đè mỗi lần khởi động. `None` là bỏ đầu ra.
    pub log_dir: Option<PathBuf>,
}

/// Tiến trình đang chạy. Drop là tắt: `watchdog` thấy kênh `stop` đóng.
struct Process {
    run: u64,
    rung: usize,
    endpoint: Endpoint,
    model: LoadedModel,
    stop: watch::Sender<Stop>,
    exited: watch::Receiver<bool>,
}

#[derive(Clone, Copy, PartialEq)]
enum Stop {
    No,
    Asked,
    /// Còn sống nhưng không trả lời được: tắt và tính như tự chết.
    Broken,
}

enum StartError {
    CannotRun,
    Failed,
    Halted,
    /// Chương trình khác lấy mất cổng giữa lúc chọn và lúc server mở.
    PortTaken,
}

struct Inner {
    binary: PathBuf,
    log_dir: Option<PathBuf>,
    limits: Limits,
    handle: Handle,
    machine: Mutex<Machine>,
    status: watch::Sender<ServerStatus>,
    model: Mutex<Option<LoadedModel>>,
    process: Mutex<Option<Arc<Process>>>,
    /// Kết quả `--list-devices`, chỉ chạy một lần mỗi phiên.
    devices: Mutex<Option<Vec<GpuDevice>>>,
    starting: tokio::sync::Mutex<()>,
    /// Tăng khi tắt AI hoặc đổi model, để dừng ngay một lần khởi động dở.
    halt: watch::Sender<u64>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct LlamaServer {
    inner: Arc<Inner>,
}

impl LlamaServer {
    /// `net` là runtime sống suốt app; mọi I/O và mọi tiến trình con nằm trên đó.
    pub fn new(config: ServerConfig, net: Handle) -> Self {
        let rungs = config.model.as_ref().map_or(0, |m| m.profile.ladder.len());
        let now = Instant::now();
        let mut machine = Machine::new(rungs, config.remembered, config.limits, now);
        if !config.enabled {
            machine.on(Event::TurnOff, now);
        }
        Self {
            inner: Arc::new(Inner {
                binary: config.binary,
                log_dir: config.log_dir,
                limits: config.limits,
                handle: net,
                status: watch::channel(machine.status()).0,
                machine: Mutex::new(machine),
                model: Mutex::new(config.model),
                process: Mutex::default(),
                devices: Mutex::default(),
                starting: tokio::sync::Mutex::default(),
                halt: watch::channel(0).0,
            }),
        }
    }

    pub fn status(&self) -> watch::Receiver<ServerStatus> {
        self.inner.status.subscribe()
    }

    /// VRAM (MiB) mà model đang chọn còn sẽ chiếm khi nạp. 0 khi nó đã nạp xong, đang tắt, hoặc chạy bằng CPU.
    /// Ai dùng chung card phải chừa phần này: thiếu nó thì AI xuống bậc chậm hơn, và nhớ bậc đó cho lần sau.
    pub fn vram_to_come(&self) -> u64 {
        let profile = match &*lock(&self.inner.model) {
            Some(model) => model.profile.clone(),
            None => return 0,
        };
        let machine = lock(&self.inner.machine);
        let rung = match machine.state {
            ServerState::Starting { rung } => rung,
            ServerState::Stopped => machine.rung,
            _ => return 0,
        };
        if machine.no_gpu || profile.ladder.get(rung).is_none_or(|r| r.is_cpu()) {
            return 0;
        }
        (f64::from(profile.vram_gb) * 1024.0) as u64
    }

    /// Nút "Thử lại" sau `Failed`. Lượt gọi kế tiếp sẽ khởi động.
    pub fn retry(&self) {
        self.inner.on(Event::Retry);
    }

    /// Rảnh bao lâu cũng không dừng, cho tới khi thôi giữ. Không tự khởi động.
    pub fn keep(&self, on: bool) {
        lock(&self.inner.machine).keep(on, Instant::now());
    }

    /// Tắt AI thì dừng tiến trình ngay, kể cả khi đang trả lời.
    pub fn set_enabled(&self, enabled: bool) {
        let action = self.inner.on(if enabled {
            Event::TurnOn
        } else {
            Event::TurnOff
        });
        self.inner.obey(action);
    }

    /// Đổi model. `remembered` là phần đã lưu cho chính model này.
    pub fn set_model(&self, model: Option<LoadedModel>, remembered: Remembered) {
        let rungs = model.as_ref().map_or(0, |m| m.profile.ladder.len());
        let action = {
            // Giữ khóa `model` suốt để không lần khởi động nào ghép model mới với bậc cũ.
            let mut slot = lock(&self.inner.model);
            *slot = model;
            lock(&self.inner.machine).set_model(rungs, remembered);
            self.inner.on(Event::ModelSet)
        };
        self.inner.obey(action);
    }

    /// Phần tải model (chưa có) gọi khi bắt đầu; xong thì gọi [`Self::set_model`].
    pub fn set_downloading(&self) {
        self.inner.on(Event::Downloading);
    }

    /// Dừng tiến trình và chờ nó thoát. Gọi khi đóng app.
    pub async fn shutdown(&self) {
        self.set_enabled(false);
        self.gone().await;
    }

    /// Chờ tiến trình vừa bị bảo dừng thoát hẳn, để file model không còn ai giữ.
    pub async fn gone(&self) {
        // Lần khởi động dở giữ khóa này tới khi con của nó đã thoát hoặc đã được ghi vào `process`.
        drop(self.inner.starting.lock().await);
        let process = lock(&self.inner.process).clone();
        if let Some(p) = process {
            let _ = p.exited.clone().wait_for(|gone| *gone).await;
        }
    }
}

impl Drop for LlamaServer {
    fn drop(&mut self) {
        self.set_enabled(false);
    }
}

#[async_trait]
impl LlmBackend for LlamaServer {
    async fn ensure_ready(&self) -> Result<Readiness, AiError> {
        let process = Inner::ready_process(&self.inner).await?;
        Ok(Readiness {
            model_id: process.model.profile.id.clone(),
            rung: process.rung,
            slower: process.rung > 0,
        })
    }

    async fn generate(&self, req: GenRequest) -> Result<ChunkStream, AiError> {
        let (opened_tx, opened) = oneshot::channel();
        let (tx, rx) = mpsc::channel(64);
        // Tạo trước khi chờ: drop future này cũng phải hủy lượt.
        let task = AbortOnDrop(self.inner.handle.spawn(run_turn(
            self.inner.clone(),
            req,
            opened_tx,
            tx,
        )));
        opened.await.map_err(|_| net_gone())??;
        Ok(Box::pin(TurnStream {
            rx,
            ended: false,
            _task: task,
        }))
    }
}

fn net_gone() -> AiError {
    AiError::Transport("luồng net đã dừng".into())
}

struct TurnStream {
    rx: mpsc::Receiver<Result<Chunk, AiError>>,
    ended: bool,
    _task: AbortOnDrop<()>,
}

impl Stream for TurnStream {
    type Item = Result<Chunk, AiError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.ended {
            return Poll::Ready(None);
        }
        let item = std::task::ready!(self.rx.poll_recv(cx)).unwrap_or_else(|| Err(net_gone()));
        self.ended = !matches!(item, Ok(Chunk::Text(_)));
        Poll::Ready(Some(item))
    }
}

/// Báo `End` dù lượt xong, lỗi hay bị hủy.
struct Turn {
    inner: Arc<Inner>,
    run: u64,
    timings: Option<Timings>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        let speed = self
            .timings
            .filter(|t| t.predicted_tokens >= MIN_TOKENS_FOR_SPEED)
            .map(|t| t.predicted_per_second);
        let action = self.inner.on(Event::End {
            run: self.run,
            speed,
        });
        self.inner.obey(action);
    }
}

async fn run_turn(
    inner: Arc<Inner>,
    req: GenRequest,
    opened: oneshot::Sender<Result<(), AiError>>,
    tx: mpsc::Sender<Result<Chunk, AiError>>,
) {
    let mut opened = Some(opened);
    let mut reran = false;
    loop {
        let (process, mut turn) = match inner.begin().await {
            Ok(x) => x,
            Err(e) => return report(e, opened, &tx).await,
        };
        let mut emitted = false;
        let body = chat_body(&process.model.profile, &req);
        let opening = timeout(inner.limits.first_chunk, process.endpoint.chat(&body)).await;
        let opening =
            opening.unwrap_or_else(|_| Err(NetError::Broken("model im lặng quá lâu".into())));
        let broken = match opening {
            Ok(stream) => {
                if let Some(o) = opened.take() {
                    let _ = o.send(Ok(()));
                }
                forward(stream, &tx, &mut emitted, &mut turn, inner.limits).await
            }
            Err(e) => Err(e),
        };
        match broken {
            Ok(()) => return,
            Err(NetError::Refused(e)) => return report(AiError::Rejected(e), opened, &tx).await,
            Err(NetError::Broken(e)) => {
                process.confirm_dead().await;
                drop(turn);
                // Đã đưa chữ ra ngoài thì chạy lại sẽ lặp chữ: để tầng trên quyết.
                if emitted || reran {
                    // Đứt vì người dùng tắt AI, hoặc đã hết lượt khởi động lại: thử lại vô ích.
                    let reason = lock(&inner.machine).unavailable();
                    let error = reason.map_or(AiError::Transport(e), AiError::Unavailable);
                    return report(error, opened, &tx).await;
                }
                reran = true;
            }
        }
    }
}

async fn forward(
    mut stream: ChatStream,
    tx: &mpsc::Sender<Result<Chunk, AiError>>,
    emitted: &mut bool,
    turn: &mut Turn,
    limits: Limits,
) -> Result<(), NetError> {
    loop {
        let limit = if *emitted {
            limits.next_chunk
        } else {
            limits.first_chunk
        };
        let next = timeout(limit, stream.next())
            .await
            .map_err(|_| NetError::Broken("model im lặng quá lâu".into()))?;
        let chunk = match next? {
            Delta::Reading => continue,
            Delta::Text(text) => Chunk::Text(RawModelText::new(text)),
            Delta::End(end) => {
                turn.timings = end.timings;
                Chunk::Done {
                    truncated: end.truncated,
                    timings: end.timings,
                }
            }
        };
        let done = matches!(chunk, Chunk::Done { .. });
        *emitted = true;
        if tx.send(Ok(chunk)).await.is_err() || done {
            return Ok(());
        }
    }
}

async fn report(
    error: AiError,
    opened: Option<oneshot::Sender<Result<(), AiError>>>,
    tx: &mpsc::Sender<Result<Chunk, AiError>>,
) {
    match opened {
        Some(o) => drop(o.send(Err(error))),
        None => drop(tx.send(Err(error)).await),
    }
}

impl Process {
    /// Kết nối đứt thường là do tiến trình chết; chờ xác nhận, không thì tắt nó.
    async fn confirm_dead(&self) {
        let mut exited = self.exited.clone();
        if timeout(Duration::from_millis(500), exited.wait_for(|gone| *gone))
            .await
            .is_err()
        {
            self.stop.send_replace(Stop::Broken);
            let _ = exited.wait_for(|gone| *gone).await;
        }
    }
}

impl Inner {
    fn on(&self, event: Event) -> Action {
        let mut machine = lock(&self.machine);
        let action = machine.on(event, Instant::now());
        // Phát khi còn giữ khóa để thứ tự trạng thái đúng với thứ tự sự kiện.
        let status = machine.status();
        self.status.send_if_modified(|old| {
            let changed = *old != status;
            *old = status;
            changed
        });
        action
    }

    fn obey(self: &Arc<Self>, action: Action) {
        if !matches!(action, Action::Stop | Action::Downshift) {
            return;
        }
        self.halt.send_modify(|n| *n += 1);
        if let Some(p) = &*lock(&self.process) {
            p.stop.send_replace(Stop::Asked);
        }
        if action == Action::Downshift {
            let inner = self.clone();
            self.handle
                .spawn(async move { drop(Self::start_if_needed(inner).await) });
        }
    }

    fn live_process(&self) -> Option<Arc<Process>> {
        let process = lock(&self.process).clone()?;
        lock(&self.machine).is_live(process.run).then_some(process)
    }

    /// Hủy lượt gọi không hủy việc nạp model: người dùng thường hỏi lại ngay sau đó.
    async fn ready_process(this: &Arc<Self>) -> Result<Arc<Process>, AiError> {
        if let Some(p) = this.live_process() {
            return Ok(p);
        }
        this.handle
            .spawn(Self::start_if_needed(this.clone()))
            .await
            .map_err(|_| net_gone())?
    }

    async fn begin(self: &Arc<Self>) -> Result<(Arc<Process>, Turn), AiError> {
        loop {
            let process = Self::ready_process(self).await?;
            // Có thể vừa bị dừng vì rảnh giữa hai dòng này; khi đó khởi động lại.
            if self.on(Event::Begin { run: process.run }) == Action::Accept {
                let turn = Turn {
                    inner: self.clone(),
                    run: process.run,
                    timings: None,
                };
                return Ok((process, turn));
            }
        }
    }

    async fn start_if_needed(self: Arc<Self>) -> Result<Arc<Process>, AiError> {
        let _one_at_a_time = self.starting.lock().await;
        loop {
            if let Some(p) = self.live_process() {
                return Ok(p);
            }
            let mut halt = self.halt.subscribe();
            let model = lock(&self.model).clone();
            let reason = lock(&self.machine).unavailable();
            let model = match (reason, model) {
                (Some(r @ (Reason::TurnedOff | Reason::Failed)), _) => {
                    return Err(AiError::Unavailable(r));
                }
                (_, Some(m)) if m.path.is_file() => m,
                (_, None) => return Err(AiError::Unavailable(Reason::NoModel)),
                _ => {
                    let action = self.on(Event::ModelGone);
                    self.obey(action);
                    return Err(AiError::Unavailable(Reason::NoModel));
                }
            };
            // Chờ tiến trình cũ trả VRAM trước khi nạp cái mới.
            let old = lock(&self.process).take();
            if let Some(old) = old {
                let _ = old.exited.clone().wait_for(|gone| *gone).await;
            }
            // Tắt AI hay đóng app không phải chờ `--list-devices` treo vì driver.
            let device = tokio::select! {
                d = self.device() => d,
                _ = halt.changed() => continue,
            };
            if halt.has_changed().unwrap_or(false) {
                continue;
            }
            let mut action = self.on(Event::Start {
                gpu: device.is_some(),
            });
            while let Action::Spawn { run, rung } = action {
                action = match self
                    .start_with_free_port(run, rung, &model, device.as_deref(), &mut halt)
                    .await
                {
                    Ok(process) => {
                        let process = Arc::new(process);
                        *lock(&self.process) = Some(process.clone());
                        match self.on(Event::Healthy { run }) {
                            Action::Accept if *process.exited.borrow() => {
                                self.on(Event::Died { run })
                            }
                            Action::Accept => return Ok(process),
                            other => {
                                process.stop.send_replace(Stop::Asked);
                                other
                            }
                        }
                    }
                    Err(StartError::Failed | StartError::PortTaken) => {
                        self.on(Event::StartFailed { run })
                    }
                    Err(StartError::CannotRun) => self.on(Event::CannotRun { run }),
                    Err(StartError::Halted) => self.on(Event::Halted { run }),
                };
            }
            let reason = lock(&self.machine).unavailable();
            if let Some(reason) = reason {
                return Err(AiError::Unavailable(reason));
            }
        }
    }

    async fn device(&self) -> Option<String> {
        let known = lock(&self.devices).clone();
        let devices = match known {
            Some(d) => d,
            None => {
                let mut cmd = self.command();
                cmd.arg("--list-devices")
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null());
                let mut server = Server::start(cmd).ok()?;
                // Đọc cả đầu ra trên luồng riêng: hết hạn thì `server` bị drop, tiến trình chết và ống đóng.
                let mut pipe = server.0.stdout.take()?;
                let read = tokio::task::spawn_blocking(move || {
                    let mut text = Vec::new();
                    pipe.read_to_end(&mut text).map(|_| text)
                });
                let Ok(Ok(Ok(out))) = timeout(Duration::from_secs(20), read).await else {
                    return None;
                };
                let found = parse_devices(&String::from_utf8_lossy(&out));
                *lock(&self.devices) = Some(found.clone());
                found
            }
        };
        let mut machine = lock(&self.machine);
        let picked = pick_device(&devices, machine.remembered.device.as_deref())?;
        machine.remembered.device = Some(picked.name.clone());
        Some(picked.id.clone())
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.binary);
        cmd.stdin(Stdio::null());
        // Biến LLAMA_ARG_* trong môi trường của người dùng sẽ đổi cấu hình đã đo.
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("LLAMA_") {
                cmd.env_remove(key);
            }
        }
        cmd
    }

    /// Mất cổng không phải lỗi của bậc, nên chọn cổng khác thay vì xuống bậc.
    async fn start_with_free_port(
        self: &Arc<Self>,
        run: u64,
        rung: usize,
        model: &LoadedModel,
        device: Option<&str>,
        halt: &mut watch::Receiver<u64>,
    ) -> Result<Process, StartError> {
        for _ in 0..3 {
            match self.start(run, rung, model, device, halt).await {
                Err(StartError::PortTaken) => {}
                other => return other,
            }
        }
        Err(StartError::PortTaken)
    }

    async fn start(
        self: &Arc<Self>,
        run: u64,
        rung: usize,
        model: &LoadedModel,
        device: Option<&str>,
        halt: &mut watch::Receiver<u64>,
    ) -> Result<Process, StartError> {
        let rung_spec = *model.profile.ladder.get(rung).ok_or(StartError::Halted)?;
        let port = free_port().map_err(|_| StartError::Failed)?;
        let mut key = [0u8; 16];
        getrandom::fill(&mut key).map_err(|_| StartError::CannotRun)?;
        let key: String = key.iter().map(|b| format!("{b:02x}")).collect();

        let mut cmd = self.command();
        cmd.args(server_args(&model.path, port, rung_spec, device))
            .env("LLAMA_API_KEY", &key);
        let log = self
            .log_dir
            .as_ref()
            .and_then(|d| std::fs::File::create(d.join(format!("llama-server.{rung}.log"))).ok());
        match log.and_then(|f| Some((f.try_clone().ok()?, f))) {
            Some((out, err)) => cmd.stdout(out).stderr(err),
            None => cmd.stdout(Stdio::null()).stderr(Stdio::null()),
        };
        let mut child = Server::start(cmd).map_err(|_| StartError::CannotRun)?;

        let endpoint = Endpoint::new(port, key);
        let healthy = async {
            while !endpoint.healthy().await {
                sleep(self.limits.health_every).await;
            }
        };
        let up = tokio::select! {
            _ = child.wait() => {
                Err(if port_is_free(port) { StartError::Failed } else { StartError::PortTaken })
            }
            _ = halt.changed() => Err(StartError::Halted),
            r = timeout(self.limits.start_timeout, healthy) => r.map_err(|_| StartError::Failed),
        };
        if let Err(e) = up {
            // Chờ thoát hẳn để bậc sau không tranh VRAM với nó.
            child.kill().await;
            return Err(e);
        }
        let (stop, stop_rx) = watch::channel(Stop::No);
        let (exited_tx, exited) = watch::channel(false);
        self.handle.spawn(watchdog(
            Arc::downgrade(self),
            run,
            child,
            stop_rx,
            exited_tx,
        ));
        Ok(Process {
            run,
            rung,
            endpoint,
            model: model.clone(),
            stop,
            exited,
        })
    }
}

/// Giữ tiến trình con: báo khi nó chết, tắt nó khi được bảo hoặc khi rảnh quá lâu.
async fn watchdog(
    inner: Weak<Inner>,
    run: u64,
    mut child: Server,
    mut stop: watch::Receiver<Stop>,
    exited: watch::Sender<bool>,
) {
    let mut wait = Duration::ZERO;
    let died = loop {
        tokio::select! {
            _ = child.wait() => break true,
            // Lỗi nghĩa là `Process` đã bị drop.
            asked = stop.changed() => break asked.is_ok() && *stop.borrow() == Stop::Broken,
            _ = sleep(wait) => {
                let Some(inner) = inner.upgrade() else { break false };
                if inner.on(Event::IdleCheck { run }) == Action::Stop {
                    break false;
                }
                // Sàn để không quay vòng khi hạn vừa chạm mà đồng hồ chưa qua hẳn.
                wait = lock(&inner.machine).idle_left(Instant::now()).max(Duration::from_millis(10));
            }
        }
    };
    child.kill().await;
    if died && let Some(inner) = inner.upgrade() {
        inner.on(Event::Died { run });
    }
    exited.send_replace(true);
    // Chết đúng lúc đang chuyển sang sẵn sàng thì lần báo trên bị bỏ qua; `start_if_needed` xem `exited`.
    if died && let Some(inner) = inner.upgrade() {
        inner.on(Event::Died { run });
    }
}

/// Tiến trình `llama-server`. Drop là tắt; app bị giết thì `zbook-platform` lo cho nó chết theo.
struct Server(Child);

impl Server {
    fn start(cmd: Command) -> std::io::Result<Self> {
        proc::spawn(cmd, Priority::Normal).map(Self)
    }

    async fn wait(&mut self) {
        while matches!(self.0.try_wait(), Ok(None)) {
            sleep(EXIT_POLL).await;
        }
    }

    async fn kill(&mut self) {
        let _ = self.0.kill();
        self.wait().await;
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Đã thoát rồi thì `kill` không làm gì. `wait` để không sót xác tiến trình.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backend::Op, model};

    fn machine(remembered: Remembered) -> (Machine, Instant) {
        let now = Instant::now();
        (Machine::new(4, remembered, Limits::default(), now), now)
    }

    fn spawned(action: Action) -> (u64, usize) {
        match action {
            Action::Spawn { run, rung } => (run, rung),
            other => panic!("chờ Spawn, nhận {other:?}"),
        }
    }

    fn start(m: &mut Machine, now: Instant) -> u64 {
        let (run, _) = spawned(m.on(Event::Start { gpu: true }, now));
        assert_eq!(m.on(Event::Healthy { run }, now), Action::Accept);
        run
    }

    fn turn(m: &mut Machine, run: u64, speed: f64, now: Instant) -> Action {
        assert_eq!(m.on(Event::Begin { run }, now), Action::Accept);
        m.on(
            Event::End {
                run,
                speed: Some(speed),
            },
            now,
        )
    }

    #[test]
    fn ladder_reaches_cpu_without_spending_restarts() {
        let (mut m, now) = machine(Remembered::default());
        let (mut run, rung) = spawned(m.on(Event::Start { gpu: true }, now));
        assert_eq!(rung, 0);
        for want in 1..4 {
            let next = spawned(m.on(Event::StartFailed { run }, now));
            assert_eq!(next.1, want);
            run = next.0;
        }
        m.on(Event::Healthy { run }, now);
        assert_eq!(m.state, ServerState::Ready { rung: 3 });
        assert!(m.status().slower && m.deaths.is_empty());
        assert_eq!(m.remembered.rung, Some(3));
    }

    #[test]
    fn all_rungs_failing_then_retry_starts_from_the_top() {
        let (mut m, now) = machine(Remembered {
            rung: Some(3),
            ..Default::default()
        });
        let (run, rung) = spawned(m.on(Event::Start { gpu: true }, now));
        assert_eq!(rung, 3);
        assert_eq!(m.on(Event::StartFailed { run }, now), Action::None);
        assert_eq!(m.state, ServerState::Failed);
        assert_eq!(m.on(Event::Start { gpu: true }, now), Action::None);
        m.on(Event::Retry, now);
        assert_eq!(spawned(m.on(Event::Start { gpu: true }, now)).1, 0);
    }

    #[test]
    fn third_death_in_window_fails_but_old_deaths_expire() {
        let (mut m, t0) = machine(Remembered::default());
        let minutes = |n: u64| t0 + Duration::from_secs(60 * n);
        for n in [0, 5, 10] {
            let run = start(&mut m, minutes(n));
            m.on(Event::Died { run }, minutes(n));
            assert_eq!(m.state, ServerState::Stopped, "phút {n}");
        }
        let run = start(&mut m, minutes(11));
        m.on(Event::Died { run }, minutes(11));
        assert_eq!(m.state, ServerState::Failed);
        m.on(Event::Retry, minutes(11));
        let run = start(&mut m, minutes(11));
        m.on(Event::Died { run }, minutes(11));
        assert_eq!(m.state, ServerState::Stopped);
    }

    #[test]
    fn three_slow_turns_in_a_row_go_down_one_rung() {
        let (mut m, now) = machine(Remembered {
            speed: vec![Some(40.0)],
            ..Default::default()
        });
        let run = start(&mut m, now);
        for speed in [19.0, 19.0, 21.0, 19.0, 19.0] {
            assert_eq!(turn(&mut m, run, speed, now), Action::None);
        }
        // Lượt không đo được không cắt chuỗi và không tính.
        m.on(Event::Begin { run }, now);
        assert_eq!(m.on(Event::End { run, speed: None }, now), Action::None);
        assert_eq!(turn(&mut m, run, 19.0, now), Action::Downshift);
        assert_eq!(spawned(m.on(Event::Start { gpu: true }, now)).1, 1);
        assert_eq!(m.remembered.speed, [Some(40.0), None, None, None]);
    }

    #[test]
    fn last_rung_never_goes_down() {
        let (mut m, now) = machine(Remembered {
            rung: Some(3),
            speed: vec![None, None, None, Some(9.0)],
            device: None,
        });
        let run = start(&mut m, now);
        for _ in 0..5 {
            assert_eq!(turn(&mut m, run, 1.0, now), Action::None);
        }
    }

    #[test]
    fn a_kept_server_waits_for_the_reader() {
        let (mut m, t0) = machine(Remembered::default());
        let run = start(&mut m, t0);
        m.keep(true, t0);
        let hour = t0 + Duration::from_secs(3_600);
        assert_eq!(m.on(Event::IdleCheck { run }, hour), Action::None);
        m.keep(false, hour);
        assert_eq!(m.idle_left(hour), Duration::from_secs(600));
        // Báo lại lần nữa không kéo dài hạn
        let later = hour + Duration::from_secs(600);
        m.keep(false, later);
        assert_eq!(m.on(Event::IdleCheck { run }, later), Action::Stop);
    }

    #[test]
    fn idle_stops_only_when_nothing_runs() {
        let (mut m, t0) = machine(Remembered::default());
        let run = start(&mut m, t0);
        let late = t0 + Duration::from_secs(601);
        m.on(Event::Begin { run }, t0);
        assert_eq!(m.on(Event::IdleCheck { run }, late), Action::None);
        m.on(Event::End { run, speed: None }, late);
        assert_eq!(m.on(Event::IdleCheck { run }, late), Action::None);
        assert_eq!(m.idle_left(late), Duration::from_secs(600));
        assert_eq!(
            m.on(Event::IdleCheck { run }, late + Duration::from_secs(600)),
            Action::Stop
        );
        assert_eq!(m.state, ServerState::Stopped);
        assert_eq!(
            m.on(Event::Begin { run }, late),
            Action::None,
            "tiến trình cũ không nhận lượt mới"
        );
    }

    #[test]
    fn off_no_model_downloading() {
        let now = Instant::now();
        let mut m = Machine::new(0, Remembered::default(), Limits::default(), now);
        assert_eq!(m.state, ServerState::NoModel);
        m.on(Event::Downloading, now);
        assert_eq!(m.state, ServerState::Downloading);
        assert_eq!(m.on(Event::Start { gpu: true }, now), Action::None);
        m.set_model(4, Remembered::default());
        m.on(Event::ModelSet, now);
        assert_eq!(m.state, ServerState::Stopped);
        let (run, _) = spawned(m.on(Event::Start { gpu: true }, now));
        assert_eq!(m.on(Event::TurnOff, now), Action::Stop);
        assert_eq!(m.on(Event::Healthy { run }, now), Action::None);
        assert_eq!(
            (m.state, m.unavailable()),
            (ServerState::Off, Some(Reason::TurnedOff))
        );
        m.on(Event::TurnOn, now);
        assert_eq!(m.state, ServerState::Stopped);
    }

    #[test]
    fn missing_gpu_uses_cpu_but_is_not_remembered() {
        let (mut m, now) = machine(Remembered {
            rung: Some(1),
            ..Default::default()
        });
        let (run, rung) = spawned(m.on(Event::Start { gpu: false }, now));
        assert_eq!(rung, 3);
        m.on(Event::Healthy { run }, now);
        turn(&mut m, run, 5.0, now);
        assert_eq!(
            m.remembered,
            Remembered {
                rung: Some(1),
                speed: vec![None; 4],
                device: None
            }
        );
    }

    #[test]
    fn discrete_gpu_wins_over_integrated_with_more_memory() {
        let out = "Available devices:\n  Vulkan0: AMD Radeon Graphics (RADV RENOIR) (16384 MiB, 15000 MiB free)\n  \
                   Vulkan1: NVIDIA GeForce GTX 1650 Ti (4096 MiB, 3900 MiB free)\n  \
                   Vulkan2: llvmpipe (LLVM 19.1.0, 256 bits) (32000 MiB, 32000 MiB free)\n";
        let devices = parse_devices(out);
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].name, "AMD Radeon Graphics (RADV RENOIR)");
        assert_eq!((devices[1].total_mib, devices[1].free_mib), (4096, 3900));
        assert_eq!(discrete_device(&devices), Some((1, &devices[1])));
        assert_eq!(discrete_device(&devices[..1]), None);
        assert_eq!(pick_device(&devices, None).unwrap().id, "Vulkan1");
        assert_eq!(
            pick_device(&devices, Some("AMD Radeon Graphics (RADV RENOIR)"))
                .unwrap()
                .id,
            "Vulkan0"
        );
        assert_eq!(
            pick_device(&devices, Some("card đã tháo")).unwrap().id,
            "Vulkan1"
        );
        assert_eq!(pick_device(&devices[..1], None).unwrap().id, "Vulkan0");
        assert_eq!(pick_device(&devices[2..], None), None);
        assert_eq!(parse_devices("Available devices:\n  (none)\n"), []);
    }

    #[test]
    fn integrated_names() {
        for name in [
            "AMD Radeon(TM) Graphics",
            "AMD Radeon 780M Graphics",
            "Intel(R) UHD Graphics 620",
            "Intel(R) Arc(TM) Graphics",
        ] {
            assert!(is_integrated(name), "{name}");
        }
        for name in [
            "AMD Radeon RX 6600",
            "Intel(R) Arc(TM) A770 Graphics",
            "Intel(R) Arc(TM) B580 Graphics",
            "NVIDIA RTX A2000",
        ] {
            assert!(!is_integrated(name), "{name}");
        }
    }

    #[test]
    fn command_line_follows_the_rung() {
        let line = |rung, device| {
            let args = server_args(Path::new("/m.gguf"), 9, rung, device);
            args.iter()
                .map(|a| a.to_str().unwrap())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let gpu = line(
            Rung {
                ngl: 33,
                ctx: 16384,
            },
            Some("Vulkan1"),
        );
        assert!(
            gpu.starts_with(
                "-m /m.gguf --host 127.0.0.1 --port 9 --device Vulkan1 -ngl 33 -c 16384 --fit off"
            ),
            "{gpu}"
        );
        assert!(gpu.ends_with("--ctx-checkpoints 8 --checkpoint-min-step 0"));
        assert!(
            line(Rung { ngl: 0, ctx: 8192 }, Some("Vulkan1"))
                .contains("--device none -ngl 0 -c 8192")
        );
    }

    #[test]
    fn thinking_is_off_for_both_models() {
        let schema = json!({"type": "object", "properties": {"z": {}, "a": {}}});
        let with = GenRequest::without_passages(Op::Keywords, "câu hỏi".into(), schema.clone(), 64)
            .with_seed(7);
        let without = GenRequest::without_passages(Op::Summary, "câu hỏi".into(), Value::Null, 64);
        let bolt = model::find("bolt-e4b-q4_k_m").unwrap();
        let body = chat_body(bolt, &with);
        assert_eq!(body["thinking_budget_tokens"], 0);
        assert_eq!(
            body["response_format"]["json_schema"]["schema"].to_string(),
            schema.to_string()
        );
        assert_eq!(
            (&body["seed"], &body["max_tokens"], &body["top_k"]),
            (&json!(7), &json!(64), &json!(20))
        );
        assert_eq!(body["messages"][1]["content"], "câu hỏi");
        assert!(
            chat_body(bolt, &without)
                .get("thinking_budget_tokens")
                .is_none()
        );
        let bonsai = chat_body(model::find("bonsai2-9b-q2_0").unwrap(), &with);
        assert_eq!(bonsai["thinking_budget_tokens"], 0);
        for body in [&body, &bonsai] {
            assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
            assert_eq!(body["cache_prompt"], true);
        }
    }
}
