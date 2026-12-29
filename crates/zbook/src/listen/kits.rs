//! Tải và xóa các gói giọng đọc. Mọi việc trên file của gói chạy nối đuôi nhau, mỗi lúc một việc.

use super::Inner;
use crate::ai::downloads::{Pace, stopped_by, wait_for};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;
use tokio::sync::oneshot;
use zbook_ai::download::{self, DownloadError, Limits, Phase, Remote};
use zbook_audio::kit::{Kit, Part};
use zbook_ui::ai::{Download, Loading};

/// Mỗi gói gồm file nào, và nối tới trang tải bằng gì.
#[derive(Clone, Copy)]
pub struct Site {
    pub parts: fn(Kit) -> &'static [Part],
    pub client: fn() -> reqwest::Result<reqwest::Client>,
}

impl Default for Site {
    fn default() -> Self {
        Self {
            parts: Kit::parts,
            client: download::client,
        }
    }
}

impl Site {
    fn size(&self, kit: Kit) -> u64 {
        (self.parts)(kit).iter().map(|p| p.size).sum()
    }
}

struct Pull(&'static Part);

impl Remote for Pull {
    fn file(&self) -> &str {
        self.0.file
    }
    fn url(&self) -> &str {
        self.0.url
    }
    fn size(&self) -> u64 {
        self.0.size
    }
    fn sha256(&self) -> &str {
        self.0.sha256
    }
}

/// File đã tải xong. Nội dung đã được kiểm lúc tải, nên từ đó chỉ cần nhìn cỡ.
fn whole(dir: &Path, part: &Part) -> bool {
    let meta = std::fs::metadata(dir.join(part.file));
    meta.is_ok_and(|m| m.is_file() && m.len() == part.size)
}

#[derive(Default)]
pub struct Kits {
    pub list: Vec<Download>,
    pub ready: Vec<Kit>,
    /// Gói đang tải, rồi tới các gói đợi lượt.
    active: Vec<Kit>,
    /// Bỏ đi là dừng file đang tải.
    stop: Option<oneshot::Sender<()>>,
    /// Việc gần nhất đã xếp hàng.
    last: Option<JoinHandle<()>>,
    /// Tăng mỗi lần dừng: việc của lượt cũ tới lượt chạy thì bỏ.
    turn: u64,
}

impl Kits {
    fn of(&mut self, kit: Kit) -> Option<&mut Download> {
        self.list.iter_mut().find(|d| d.id == kit.id())
    }

    fn pause(&mut self) {
        for kit in std::mem::take(&mut self.active) {
            if let Some(download) = self.of(kit) {
                download.state = Loading::Paused;
            }
        }
        self.stop = None;
        self.turn += 1;
    }

    fn put(&mut self, kit: Kit, got: u64, total: u64, state: Loading) {
        let id = kit.id().to_owned();
        self.list.retain(|d| d.id != id);
        self.list.push(Download {
            id,
            got,
            total,
            state,
        });
    }
}

pub(super) fn kit_dir(data: &Path) -> PathBuf {
    data.join("models").join("voice")
}

impl Inner {
    pub(super) fn kit_dir(&self) -> PathBuf {
        kit_dir(&self.data)
    }

    /// Gói nào đã đủ, gói nào còn dở từ lần trước.
    pub(super) fn look_for_kits(&self) {
        let dir = self.kit_dir();
        for kit in Kit::ALL {
            let parts = (self.site.parts)(kit);
            let ready = parts.iter().all(|part| whole(&dir, part));
            let got = self.kit_got(kit);
            let mut kits = self.kits();
            kits.ready.retain(|k| *k != kit);
            if ready {
                kits.ready.push(kit);
            } else if got > 0 {
                kits.put(kit, got, self.site.size(kit), Loading::Paused);
            }
        }
    }

    fn kit_got(&self, kit: Kit) -> u64 {
        let dir = self.kit_dir();
        let got = |part: &'static Part| match whole(&dir, part) {
            true => part.size,
            false => download::done(&dir, &Pull(part)),
        };
        (self.site.parts)(kit).iter().map(got).sum()
    }

    /// Chạy sau mọi việc đã xếp hàng.
    fn queue(self: &Arc<Self>, work: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let mut kits = self.kits();
        let (inner, before) = (self.clone(), kits.last.take());
        let run = move || {
            wait_for(before);
            work(&inner);
        };
        let thread = std::thread::Builder::new().name("voice-load".into());
        match thread.spawn(run) {
            Ok(thread) => kits.last = Some(thread),
            Err(e) => self.log.line(&format!("tải giọng đọc: {e}")),
        }
    }

    pub(super) fn download(self: &Arc<Self>, kit: Kit) {
        let turn = {
            let mut kits = self.kits();
            if kits.active.contains(&kit) {
                return;
            }
            kits.active.push(kit);
            let state = Loading::Running { rate: None };
            let total = self.site.size(kit);
            match kits.of(kit) {
                Some(download) => download.state = state,
                None => kits.put(kit, 0, total, state),
            }
            kits.turn
        };
        self.queue(move |inner| inner.load(kit, turn));
        self.changed();
    }

    fn load(&self, kit: Kit, turn: u64) {
        let (stop, stopped) = oneshot::channel();
        {
            let mut kits = self.kits();
            if kits.turn != turn {
                return;
            }
            kits.stop = Some(stop);
        }
        let done = self.fetch(kit, turn, stopped);
        if let Err(error) = &done
            && !matches!(error, DownloadError::Stopped)
        {
            self.log.line(&format!("tải gói {}: {error}", kit.id()));
        }
        let got = self.kit_got(kit);
        let mut kits = self.kits();
        let current = kits.turn == turn;
        if current {
            kits.active.retain(|k| *k != kit);
            kits.stop = None;
        }
        match done {
            Ok(()) => {
                kits.list.retain(|d| d.id != kit.id());
                kits.ready.push(kit);
            }
            Err(error) => {
                // Đã bấm tải tiếp thì trạng thái là của lượt sau
                let again = kits.active.contains(&kit);
                let state = stopped_by(error, &self.kit_dir());
                if let Some(download) = kits.of(kit).filter(|_| !again) {
                    (download.got, download.state) = (got, state);
                }
            }
        }
        drop(kits);
        self.changed();
    }

    fn fetch(
        &self,
        kit: Kit,
        turn: u64,
        mut stopped: oneshot::Receiver<()>,
    ) -> Result<(), DownloadError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let client = (self.site.client)().map_err(std::io::Error::other)?;
        let (dir, limits) = (self.kit_dir(), Limits::default());
        let mut pace = Pace::default();
        let mut before = 0;
        for part in (self.site.parts)(kit) {
            if !whole(&dir, part) {
                let tell = |phase: Phase, got: u64| {
                    let got = before + got;
                    let state = match &phase {
                        Phase::Loading => Loading::Running {
                            rate: pace.rate(Instant::now(), got),
                        },
                        Phase::Offline(why) => {
                            self.log.line(&format!("tải {}: {why}", part.file));
                            pace = Pace::default();
                            Loading::Offline
                        }
                        Phase::Checking => Loading::Checking,
                    };
                    let mut kits = self.kits();
                    if kits.turn == turn
                        && let Some(download) = kits.of(kit)
                    {
                        (download.got, download.state) = (got, state);
                    }
                    drop(kits);
                    self.changed();
                };
                // Mỗi file một cặp dây dừng, nối vào dây chung của cả gói
                let (stop, rest) = oneshot::channel();
                let pull = Pull(part);
                let work = download::download(&client, &pull, &dir, &limits, rest, tell);
                let done = runtime.block_on(async {
                    tokio::pin!(work);
                    tokio::select! {
                        done = &mut work => done,
                        _ = &mut stopped => {
                            drop(stop);
                            work.await
                        }
                    }
                });
                if let Err(e) = done {
                    // Đang hỏi tên miền lúc mất mạng thì có thể kẹt nửa phút, không đợi
                    runtime.shutdown_background();
                    return Err(e);
                }
            }
            before += part.size;
        }
        Ok(())
    }

    pub(super) fn pause_download(&self) {
        self.kits().pause();
        self.changed();
    }

    /// Bỏ phần đã tải dở của một gói.
    pub(super) fn drop_download(self: &Arc<Self>, kit: Kit) {
        {
            let mut kits = self.kits();
            if kits.active.contains(&kit) {
                kits.pause();
            }
            kits.list.retain(|d| d.id != kit.id());
        }
        self.queue(move |inner| {
            // Bấm tải lại ngay sau đó thì việc xóa này vẫn chạy trước lượt tải
            if let Err(e) = inner.remove_files(kit) {
                inner.log.line(&format!("bỏ gói {}: {e:#}", kit.id()));
            }
        });
        self.changed();
    }

    fn remove_files(&self, kit: Kit) -> std::io::Result<()> {
        let dir = self.kit_dir();
        for part in (self.site.parts)(kit) {
            for path in [dir.join(part.file), download::part_path(&dir, &Pull(part))] {
                match std::fs::remove_file(path) {
                    Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Xóa gói đã tải xong. Kết quả tới qua ống trả về.
    pub(super) fn remove_kit(self: &Arc<Self>, kit: Kit) -> flume::Receiver<std::io::Result<()>> {
        self.kits().ready.retain(|k| *k != kit);
        let (tell, done) = flume::bounded(1);
        self.queue(move |inner| {
            inner.wait_gone(None);
            let removed = inner.remove_files(kit);
            inner.look_for_kits();
            let _ = tell.send(removed);
            inner.changed();
        });
        self.changed();
        done
    }

    /// Dừng việc tải và chờ file được buông ra.
    pub(super) fn stop_kits(&self) {
        let last = {
            let mut kits = self.kits();
            kits.pause();
            kits.last.take()
        };
        wait_for(last);
    }
}
