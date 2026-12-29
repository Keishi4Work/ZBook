//! Các file model đang tải hoặc tải dở. Mỗi lúc chỉ tải một file, ở luồng riêng: ghi và kiểm vài GB trên luồng
//! `net` thì câu trả lời của AI bị khựng.

use super::{Inner, State, lock};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use zbook_ai::download::{self, DownloadError, Limits, Phase};
use zbook_ai::model::{ModelProfile, models};
use zbook_ui::ai::{Download, Loading};

/// Model nào tải được, và nối tới trang tải bằng gì.
#[derive(Clone, Copy)]
pub struct Site {
    pub models: &'static [ModelProfile],
    pub client: fn() -> reqwest::Result<reqwest::Client>,
}

impl Default for Site {
    fn default() -> Self {
        Self {
            models: models(),
            client: download::client,
        }
    }
}

impl Site {
    pub(super) fn find(&self, id: &str) -> Option<&'static ModelProfile> {
        self.models.iter().find(|m| m.id == id)
    }
}

#[derive(Default)]
pub(super) struct Downloads {
    pub list: Vec<Download>,
    running: Option<Running>,
    /// Luồng vừa được bảo dừng. Việc sau trên cùng file phải đợi nó buông file ra.
    last: Option<JoinHandle<()>>,
    turn: u64,
}

struct Running {
    id: String,
    turn: u64,
    /// Bỏ đi là dừng.
    _stop: oneshot::Sender<()>,
    pace: Pace,
}

/// Tốc độ trung bình vài giây gần nhất.
#[derive(Default)]
pub(crate) struct Pace(VecDeque<(Instant, u64)>);

const PACE_OVER: Duration = Duration::from_secs(5);
const PACE_FROM: Duration = Duration::from_secs(1);

impl Pace {
    pub(crate) fn rate(&mut self, now: Instant, got: u64) -> Option<u64> {
        // Tải lại từ đầu thì số cũ không còn nghĩa
        if self.0.back().is_some_and(|(_, before)| *before > got) {
            self.0.clear();
        }
        self.0.push_back((now, got));
        while self.0.len() > 2 && now - self.0[0].0 > PACE_OVER {
            self.0.pop_front();
        }
        let (since, from) = self.0[0];
        let took = now - since;
        (took >= PACE_FROM).then(|| ((got - from) as f64 / took.as_secs_f64()) as u64)
    }
}

impl Downloads {
    pub(super) fn of(&mut self, id: &str) -> Option<&mut Download> {
        self.list.iter_mut().find(|d| d.id == id)
    }

    pub(super) fn forget(&mut self, id: &str) {
        self.list.retain(|d| d.id != id);
    }

    /// Dừng file đang tải, phần đã tải còn nguyên.
    pub(super) fn pause(&mut self) {
        if let Some(running) = self.running.take()
            && let Some(download) = self.of(&running.id)
        {
            download.state = Loading::Paused;
        }
    }

    fn is_current(&self, turn: u64) -> bool {
        self.running.as_ref().is_some_and(|r| r.turn == turn)
    }

    fn hear(&mut self, turn: u64, phase: &Phase, got: u64) {
        let Some(running) = self.running.as_mut().filter(|r| r.turn == turn) else {
            return;
        };
        let state = match phase {
            Phase::Loading => Loading::Running {
                rate: running.pace.rate(Instant::now(), got),
            },
            Phase::Offline(_) => {
                running.pace = Pace::default();
                Loading::Offline
            }
            Phase::Checking => Loading::Checking,
        };
        let id = running.id.clone();
        if let Some(download) = self.of(&id) {
            (download.got, download.state) = (got, state);
        }
    }
}

/// Việc tải đang chuyển sang thư mục khác. Thư mục cũ và phần đã tải ở đó còn giữ tới khi thư mục mới
/// nhận được dữ liệu: nó có thể chỉ đọc, hết chỗ, hay là ổ đã rút.
struct Move {
    old_part: PathBuf,
    done: bool,
}

impl Inner {
    fn dir_of(&self, id: &str) -> PathBuf {
        self.dir_in(&lock(&self.state), id)
    }

    fn dir_in(&self, state: &State, id: &str) -> PathBuf {
        let dir = state.config.dirs.get(id).cloned();
        dir.unwrap_or_else(|| self.models_dir.clone())
    }

    /// Các file tải dở từ lần mở trước.
    pub(super) fn find_unfinished(&self) {
        for model in self.site.models {
            let got = download::done(&self.dir_of(&model.id), model);
            let mut state = lock(&self.state);
            if got > 0 && !state.ready.contains(&model.id) {
                state.downloads.list.push(Download {
                    id: model.id.clone(),
                    got,
                    total: model.size,
                    state: Loading::Paused,
                });
            }
        }
    }

    pub(super) fn download(self: &Arc<Self>, id: &str, to: Option<PathBuf>) {
        let Some(model) = self.site.find(id) else {
            return;
        };
        let old = self.dir_of(id);
        let (stop, stopped) = oneshot::channel();
        let mut state = lock(&self.state);
        let running = state.downloads.running.as_ref();
        if to.is_none() && running.is_some_and(|r| r.id == id) {
            return;
        }
        state.downloads.pause();
        let moved = to.filter(|to| *to != old);
        let mut moving = moved.is_some().then(|| Move {
            old_part: download::part_path(&old, model),
            done: false,
        });
        let dir = moved.unwrap_or(old);
        if moving.is_some() {
            state.downloads.forget(id);
        }
        let downloads = &mut state.downloads;
        let loading = Loading::Running { rate: None };
        match downloads.of(id) {
            Some(download) => download.state = loading,
            None => downloads.list.push(Download {
                id: id.to_owned(),
                got: 0,
                total: model.size,
                state: loading,
            }),
        }
        downloads.turn += 1;
        let turn = downloads.turn;
        downloads.running = Some(Running {
            id: id.to_owned(),
            turn,
            _stop: stop,
            pace: Pace::default(),
        });
        let (inner, before) = (self.clone(), downloads.last.take());
        let work = move || {
            wait_for(before);
            let done = inner.fetch(model, &dir, &mut moving, turn, stopped);
            match moving.filter(|moving| !moving.done) {
                Some(moving) if done.is_ok() => inner.remove(&moving.old_part),
                Some(_) => inner.remove(&download::part_path(&dir, model)),
                None => {}
            }
            inner.fetched(model, &dir, turn, done);
        };
        let thread = std::thread::Builder::new().name("model-load".into());
        match thread.spawn(work) {
            Ok(thread) => downloads.last = Some(thread),
            Err(error) => {
                downloads.running = None;
                if let Some(download) = downloads.of(id) {
                    download.state = Loading::Failed(error.to_string());
                }
            }
        }
        drop(state);
        self.changed();
    }

    fn fetch(
        &self,
        model: &ModelProfile,
        dir: &Path,
        moving: &mut Option<Move>,
        turn: u64,
        stopped: oneshot::Receiver<()>,
    ) -> Result<PathBuf, DownloadError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let client = (self.site.client)().map_err(std::io::Error::other)?;
        let tell = |phase: Phase, got| {
            if let Phase::Offline(why) = &phase {
                self.log.line(&format!("tải {}: {why}", model.id));
            }
            lock(&self.state).downloads.hear(turn, &phase, got);
            if let Some(moving) = moving.as_mut().filter(|moving| got > 0 && !moving.done) {
                self.settle(model, dir, turn, moving);
            }
            self.changed();
        };
        let limits = Limits::default();
        let work = download::download(&client, model, dir, &limits, stopped, tell);
        let done = runtime.block_on(work);
        // Đang hỏi tên miền lúc mất mạng thì có thể kẹt nửa phút, không đợi
        runtime.shutdown_background();
        done
    }

    /// Thư mục mới đã nhận dữ liệu: nhớ nó và bỏ phần đã tải ở chỗ cũ.
    fn settle(&self, model: &ModelProfile, dir: &Path, turn: u64, moving: &mut Move) {
        let mut state = lock(&self.state);
        if !state.downloads.is_current(turn) {
            return;
        }
        (state.config.dirs).insert(model.id.clone(), dir.to_owned());
        drop(state);
        moving.done = true;
        self.save();
        self.remove(&moving.old_part);
    }

    fn fetched(
        &self,
        model: &'static ModelProfile,
        dir: &Path,
        turn: u64,
        done: Result<PathBuf, DownloadError>,
    ) {
        let done = done.and_then(|path| Ok(super::Chosen::new(&model.id, &path)?));
        let got = download::done(&self.dir_of(&model.id), model);
        if let Err(error) = &done
            && !matches!(error, DownloadError::Stopped)
        {
            (self.log).line(&format!("tải {} vào {}: {error}", model.id, dir.display()));
        }
        let mut state = lock(&self.state);
        let current = state.downloads.is_current(turn);
        if current {
            state.downloads.running = None;
        }
        let failed = match done {
            Ok(chosen) => {
                state.downloads.forget(&model.id);
                state.keep(chosen.clone());
                // Đang dùng model khác thì để người dùng tự đổi
                if state.model.is_none() && state.checking.is_none() {
                    self.adopt(&mut state, model, chosen);
                }
                drop(state);
                self.save();
                return self.changed();
            }
            Err(error) => stopped_by(error, dir),
        };
        // Đã bấm tải tiếp thì trạng thái là của lượt sau
        let again = (state.downloads.running.as_ref()).is_some_and(|r| r.id == model.id);
        if let Some(download) = state.downloads.of(&model.id).filter(|_| !again) {
            (download.got, download.state) = (got, failed);
        }
        drop(state);
        self.changed();
    }

    pub(super) fn pause_download(&self) {
        lock(&self.state).downloads.pause();
        self.changed();
    }

    pub(super) fn drop_download(self: &Arc<Self>, id: &str) {
        let Some(model) = self.site.find(id) else {
            return;
        };
        self.drop_part(&mut lock(&self.state), model, None);
        self.changed();
    }

    /// Thôi tải `model`, xóa phần đã tải trừ khi nó là `keep`. Lần sau tải lại vào chỗ mặc định.
    pub(super) fn drop_part(
        self: &Arc<Self>,
        state: &mut State,
        model: &ModelProfile,
        keep: Option<&Path>,
    ) {
        let part = download::part_path(&self.dir_in(state, &model.id), model);
        let moved = state.config.dirs.remove(&model.id).is_some();
        let downloads = &mut state.downloads;
        if (downloads.running.as_ref()).is_some_and(|r| r.id == model.id) {
            downloads.pause();
        }
        downloads.forget(&model.id);
        let part = (keep != Some(&*part)).then_some(part);
        let (inner, before) = (self.clone(), downloads.last.take());
        let work = move || {
            wait_for(before);
            if let Some(part) = part {
                inner.remove(&part);
            }
            if moved {
                inner.save();
            }
        };
        let thread = std::thread::Builder::new().name("model-load".into());
        downloads.last = thread.spawn(work).ok();
    }

    fn remove(&self, part: &Path) {
        if let Err(e) = std::fs::remove_file(part)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            self.log.line(&format!("xóa {}: {e}", part.display()));
        }
    }
}

/// Trạng thái sau một lượt tải không tới đích.
pub(crate) fn stopped_by(error: DownloadError, dir: &Path) -> Loading {
    match error {
        DownloadError::Stopped => Loading::Paused,
        DownloadError::NoSpace { need, free } => Loading::NoSpace { need, free },
        DownloadError::Damaged => Loading::Damaged,
        DownloadError::Io(e) if e.raw_os_error().is_some() => Loading::Unwritable(dir.to_owned()),
        error => Loading::Failed(error.to_string()),
    }
}

pub(crate) fn wait_for(before: Option<JoinHandle<()>>) {
    if let Some(before) = before {
        let _ = before.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_follows_the_last_seconds() {
        let (mut pace, start) = (Pace::default(), Instant::now());
        let at = |s: u64| start + Duration::from_secs(s);
        assert_eq!(pace.rate(at(0), 0), None);
        assert_eq!(pace.rate(at(1), 100), Some(100));
        for s in 2..20 {
            pace.rate(at(s), 100 * s);
        }
        // Nhanh gấp mười từ giây 20
        for s in 0..6 {
            pace.rate(at(20 + s), 2_000 + 1_000 * s);
        }
        assert_eq!(pace.rate(at(26), 8_000), Some(1_000));
        assert_eq!(pace.rate(at(27), 0), None);
    }
}
