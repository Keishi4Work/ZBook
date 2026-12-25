//! Luồng `pdf-render`: nơi duy nhất trong tiến trình chính gọi PDFium (07 mục 4.2, 4.3).

use crate::bitmap::Bitmap;
use crate::error::{Error, Result};
use crate::file::{PageSize, PdfFile, Strip, needs_strips};
use crate::marker::{DrawMark, Marker};
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use zbook_core::{DocId, PageIx};

/// Số file giữ sẵn handle (N2).
pub const OPEN_DOCS: usize = 8;
const HEAVY: Duration = Duration::from_millis(100);

/// Nhỏ hơn thì làm trước. Cùng mức thì theo thứ tự gửi.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Priority {
    /// Đang nhìn thấy, ở pane đang focus.
    Focused,
    /// Đang nhìn thấy, ở pane kia.
    Visible,
    /// Cỡ trang khi mở file.
    Layout,
    /// Một màn hình kế tiếp theo hướng cuộn.
    Ahead,
    Thumbnail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RenderSpec {
    pub page: PageIx,
    /// Bề rộng cả trang, theo pixel thiết bị.
    pub width: u32,
    /// `None`: cả trang. Bắt buộc có khi [`needs_strips`] hoặc [`RenderThread::prefers_strips`].
    pub strip: Option<Strip>,
}

#[derive(Debug)]
pub struct Rendered {
    pub bitmap: Bitmap,
    /// Dòng pixel đầu tiên của ảnh trong trang.
    pub y: u32,
    pub took: Duration,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocLayout {
    pub pages: Vec<PageSize>,
}

/// Phiếu chờ kết quả. Bỏ phiếu là rút yêu cầu: chưa chạy thì không chạy nữa.
#[must_use = "bỏ phiếu là rút yêu cầu"]
pub struct Ticket<T> {
    rx: flume::Receiver<Result<T>>,
    tag: Tag,
}

impl<T> Ticket<T> {
    /// Chờ và chặn luồng. Không gọi trên luồng giao diện.
    pub fn wait(self) -> Result<T> {
        self.rx.recv().unwrap_or(Err(Error::Cancelled))
    }

    pub async fn recv(&self) -> Result<T> {
        self.rx.recv_async().await.unwrap_or(Err(Error::Cancelled))
    }

    pub fn try_recv(&self) -> Option<Result<T>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(flume::TryRecvError::Empty) => None,
            Err(flume::TryRecvError::Disconnected) => Some(Err(Error::Cancelled)),
        }
    }

    /// Đổi mức ưu tiên khi trang cuộn vào hoặc ra khỏi tầm nhìn.
    pub fn set_priority(&self, priority: Priority) {
        self.tag.priority.store(priority as u8, Ordering::Relaxed);
    }
}

impl<T> Drop for Ticket<T> {
    fn drop(&mut self) {
        self.tag.withdrawn.store(true, Ordering::Relaxed);
    }
}

/// Phần dùng chung giữa phiếu và hàng đợi.
#[derive(Clone)]
struct Tag {
    priority: Arc<AtomicU8>,
    withdrawn: Arc<AtomicBool>,
}

impl Tag {
    fn new(priority: Priority) -> Self {
        Self {
            priority: Arc::new(AtomicU8::new(priority as u8)),
            withdrawn: Arc::default(),
        }
    }
}

/// Hàng đợi vài chục phần tử, quét thẳng cho đơn giản vì mức ưu tiên đổi được khi đang chờ.
struct Queue<J>(Vec<(Tag, J)>);

impl<J> Queue<J> {
    fn push(&mut self, tag: Tag, job: J) {
        self.0.push((tag, job));
    }

    fn pop(&mut self) -> Option<J> {
        self.0
            .retain(|(tag, _)| !tag.withdrawn.load(Ordering::Relaxed));
        let best =
            (0..self.0.len()).min_by_key(|&i| self.0[i].0.priority.load(Ordering::Relaxed))?;
        Some(self.0.remove(best).1)
    }
}

enum Job {
    Layout {
        doc: DocId,
        source: Source,
        reply: flume::Sender<Result<DocLayout>>,
    },
    Render {
        doc: DocId,
        spec: RenderSpec,
        reply: flume::Sender<Result<Rendered>>,
    },
}

#[derive(Clone)]
struct Source {
    path: PathBuf,
    /// Chỉ ở trong bộ nhớ (07 mục 5.1).
    password: Option<String>,
}

struct State {
    queue: Queue<Job>,
    sources: HashMap<DocId, Source>,
    /// File cần bỏ handle đang giữ vì vừa đóng.
    stale: Vec<DocId>,
    heavy: HashSet<(DocId, PageIx)>,
    stop: bool,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Bỏ đối tượng này thì chờ việc đang làm xong chừng này thôi. Quá hạn thì file đánh dấu còn lại và trang đó bị coi
/// là làm sập app, nên để dư cho trang chậm mà lành.
const STOP_WITHIN: Duration = Duration::from_secs(2);

/// Bỏ đối tượng này thì luồng dừng sau việc đang làm, phiếu còn chờ nhận [`Error::Cancelled`].
pub struct RenderThread {
    shared: Arc<Shared>,
    join: Option<JoinHandle<()>>,
}

impl RenderThread {
    /// `marker`: file ghi trang đang vẽ, đọc lại bằng [`crate::take_mark`] ở lần mở app sau.
    pub fn start(marker: &Path) -> std::io::Result<Self> {
        let marker = Marker::create(marker)?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                queue: Queue(Vec::new()),
                sources: HashMap::new(),
                stale: Vec::new(),
                heavy: HashSet::new(),
                stop: false,
            }),
            wake: Condvar::new(),
        });
        let worker = Worker {
            shared: shared.clone(),
            marker,
            open: Vec::new(),
        };
        let join = std::thread::Builder::new()
            .name("pdf-render".into())
            .spawn(move || worker.run())?;
        Ok(Self {
            shared,
            join: Some(join),
        })
    }

    /// Khai báo file và lấy cỡ mọi trang. Gọi lại với mật khẩu khác khi lần trước báo thiếu hoặc sai mật khẩu.
    /// Mở hỏng thì khai báo cũ còn nguyên: pane khác có thể đang xem chính file này.
    pub fn open(&self, doc: DocId, path: PathBuf, password: Option<String>) -> Ticket<DocLayout> {
        let source = Source { path, password };
        self.submit(self.shared.lock(), Priority::Layout, |reply| Job::Layout {
            doc,
            source,
            reply,
        })
    }

    /// File chưa [`Self::open`] thì báo [`Error::NotFound`].
    pub fn render(&self, doc: DocId, spec: RenderSpec, priority: Priority) -> Ticket<Rendered> {
        self.submit(self.shared.lock(), priority, |reply| Job::Render {
            doc,
            spec,
            reply,
        })
    }

    /// Bỏ handle và mật khẩu của file. Gỡ khỏi project hoặc đóng tab cuối cùng thì gọi.
    pub fn close(&self, doc: DocId) {
        let mut state = self.shared.lock();
        let opens = |job: &Job| matches!(job, Job::Layout { doc: d, .. } if *d == doc);
        state.queue.0.retain(|(_, job)| !opens(job));
        state.sources.remove(&doc);
        state.heavy.retain(|(d, _)| *d != doc);
        state.stale.push(doc);
        self.shared.wake.notify_one();
    }

    /// Trang quá 12 megapixel, hoặc lần trước vẽ mất hơn 100 ms: chỉ nên xin từng dải nhìn thấy.
    pub fn prefers_strips(&self, doc: DocId, page: PageIx, width: u32, height: u32) -> bool {
        needs_strips(width, height) || self.shared.lock().heavy.contains(&(doc, page))
    }

    fn submit<T>(
        &self,
        mut state: MutexGuard<'_, State>,
        priority: Priority,
        job: impl FnOnce(flume::Sender<Result<T>>) -> Job,
    ) -> Ticket<T> {
        let (reply, rx) = flume::bounded(1);
        let tag = Tag::new(priority);
        state.queue.push(tag.clone(), job(reply));
        self.shared.wake.notify_one();
        Ticket { rx, tag }
    }
}

impl Drop for RenderThread {
    fn drop(&mut self) {
        self.shared.lock().stop = true;
        self.shared.wake.notify_one();
        let Some(join) = self.join.take() else {
            return;
        };
        // PDFium có thể kẹt ở một trang hỏng: thoát app không được treo theo.
        let since = Instant::now();
        while !join.is_finished() {
            if since.elapsed() > STOP_WITHIN {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let _ = join.join();
    }
}

struct Worker {
    shared: Arc<Shared>,
    marker: Marker,
    /// Mới dùng nằm cuối.
    open: Vec<(DocId, PdfFile)>,
}

impl Worker {
    fn run(mut self) {
        while let Some((job, stale)) = self.next() {
            self.open.retain(|(doc, _)| !stale.contains(doc));
            let Some(job) = job else { continue };
            match job {
                Job::Layout { doc, source, reply } => {
                    let r = self.guarded(doc, None, |w| w.declare(doc, source));
                    let _ = reply.send(r);
                }
                Job::Render { doc, spec, reply } => {
                    let r = self.guarded(doc, Some(spec.page), |w| {
                        let file = w.file(doc)?;
                        let started = Instant::now();
                        let bitmap = match spec.strip {
                            None => file.render(spec.page, spec.width)?,
                            Some(strip) => file.render_strip(spec.page, spec.width, strip)?,
                        };
                        Ok(Rendered {
                            bitmap,
                            y: spec.strip.map_or(0, |s| s.y),
                            took: started.elapsed(),
                        })
                    });
                    if spec.strip.is_none() && r.as_ref().is_ok_and(|r| r.took > HEAVY) {
                        self.shared.lock().heavy.insert((doc, spec.page));
                    }
                    let _ = reply.send(r);
                }
            }
        }
        self.shared.lock().queue.0.clear();
    }

    /// Chờ việc kế tiếp. `None` là dừng.
    fn next(&self) -> Option<(Option<Job>, Vec<DocId>)> {
        let mut state = self.shared.lock();
        loop {
            if state.stop {
                return None;
            }
            let job = state.queue.pop();
            if job.is_some() || !state.stale.is_empty() {
                return Some((job, std::mem::take(&mut state.stale)));
            }
            state = self
                .shared
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Đánh dấu trước khi vào PDFium, và giữ cho một lần panic không làm chết luồng.
    fn guarded<T>(
        &mut self,
        doc: DocId,
        page: Option<PageIx>,
        work: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        self.marker.set(Some(DrawMark { doc, page }));
        let r = catch_unwind(AssertUnwindSafe(|| work(self)));
        self.marker.set(None);
        r.unwrap_or_else(|_| {
            self.open.retain(|(d, _)| *d != doc);
            Err(Error::Pdfium("luồng vẽ gặp lỗi bất ngờ".into()))
        })
    }

    fn declare(&mut self, doc: DocId, source: Source) -> Result<DocLayout> {
        let file = PdfFile::open(&source.path, source.password.as_deref())?;
        let pages = file.page_sizes();
        self.open.retain(|(d, _)| *d != doc);
        self.keep(doc, file);
        self.shared.lock().sources.insert(doc, source);
        Ok(DocLayout { pages })
    }

    fn keep(&mut self, doc: DocId, file: PdfFile) {
        if self.open.len() == OPEN_DOCS {
            self.open.remove(0);
        }
        self.open.push((doc, file));
    }

    fn file(&mut self, doc: DocId) -> Result<&PdfFile> {
        if let Some(at) = self.open.iter().position(|(d, _)| *d == doc) {
            self.open[at..].rotate_left(1);
        } else {
            let source = self
                .shared
                .lock()
                .sources
                .get(&doc)
                .cloned()
                .ok_or(Error::NotFound)?;
            let file = PdfFile::open(&source.path, source.password.as_deref())?;
            self.keep(doc, file);
        }
        Ok(&self.open.last().expect("vừa thêm hoặc vừa đưa về cuối").1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_orders_by_priority_then_arrival() {
        let mut q = Queue(Vec::new());
        let mut tags = Vec::new();
        for (name, p) in [
            ("thumb", Priority::Thumbnail),
            ("ahead", Priority::Ahead),
            ("visible-1", Priority::Visible),
            ("focus", Priority::Focused),
            ("visible-2", Priority::Visible),
            ("layout", Priority::Layout),
            ("gone", Priority::Focused),
        ] {
            let tag = Tag::new(p);
            tags.push(tag.clone());
            q.push(tag, name);
        }
        tags[6].withdrawn.store(true, Ordering::Relaxed);
        // Ảnh nhỏ cuộn vào tầm nhìn khi còn đang chờ.
        tags[0]
            .priority
            .store(Priority::Focused as u8, Ordering::Relaxed);
        let order: Vec<_> = std::iter::from_fn(|| q.pop()).collect();
        assert_eq!(
            order,
            [
                "thumb",
                "focus",
                "visible-1",
                "visible-2",
                "layout",
                "ahead"
            ]
        );
    }
}
