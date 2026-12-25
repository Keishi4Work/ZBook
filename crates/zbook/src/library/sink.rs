//! Ghi kết quả của worker vào kho và báo giao diện. Chạy trên luồng `ingest`.

use super::rows::{Rows, Trouble};
use crate::log::Log;
use crate::pdf::BlockedPages;
use gpui::SharedString;
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use zbook_core::text::quality::Lang;
use zbook_core::tuning::PAGE_MAX_CRASHES;
use zbook_core::{DocId, PageIx, ProjectId};
use zbook_ingest::{
    Activity, DocProgress, IngestSink, OcrReason, OpenProblem, PageContent, SinkError, SinkResult,
    Status, TextSource,
};
use zbook_pdf::{OutlineItem, PageSize};
use zbook_platform::install;
use zbook_store::doc::DocState;
use zbook_store::{Connection, Error, Store, doc, page};
use zbook_ui::service::{AppEvent, DocJob, DocStatus, JobState, Jobs, PdfItem};
use zbook_ui::strings;

pub struct StoreSink {
    store: Store,
    rows: Rows,
    events: flume::Sender<AppEvent>,
    log: Arc<Log>,
    crashing: BlockedPages,
    last: Vec<DocProgress>,
    /// Lý do việc nền đang bị chặn, để chỉ ghi log một lần.
    blocked: Option<String>,
    /// File có thay đổi không thấy được qua số trang.
    dirty: BTreeSet<DocId>,
    /// Lần ghi gần nhất hỏng vì hết đĩa. `Cell` vì mọi lần ghi đều qua `&self`.
    full: Cell<bool>,
    pace: Pace,
    listed: HashMap<DocId, Listed>,
    /// Số trang đã nhận dạng từ đầu phiên, của file chưa xong.
    recognized: HashMap<DocId, u32>,
    last_done: Option<(SharedString, u32)>,
    /// Số trang bỏ cuộc trong phiên này.
    failures: u32,
}

/// Phần của hàng trong sidebar mà bảng Việc nền cần.
struct Listed {
    project: ProjectId,
    title: SharedString,
    ocr: Option<(u32, u32)>,
}

impl Listed {
    fn new(project: ProjectId, item: &PdfItem) -> Self {
        Self {
            project,
            title: item.title.clone(),
            ocr: match item.status {
                DocStatus::Ocr { done, total } => Some((done, total)),
                _ => None,
            },
        }
    }
}

/// Nhịp nhận dạng của những trang gần đây, để đoán thời gian còn lại.
#[derive(Default)]
struct Pace(VecDeque<Instant>);

impl Pace {
    /// Ít hơn thì trang khó và trang dễ lệch nhau quá nhiều để đoán.
    const LEAST: usize = 10;
    const MOST: usize = 30;

    fn page(&mut self, now: Instant) {
        if self.0.len() > Self::MOST {
            self.0.pop_front();
        }
        self.0.push_back(now);
    }

    /// Nghỉ rồi thì khoảng nghỉ không tính vào nhịp.
    fn stop(&mut self) {
        self.0.clear();
    }

    /// Số phút cho `pages` trang nữa, làm tròn lên.
    fn minutes(&self, pages: u32) -> Option<u32> {
        let steps = self.0.len().checked_sub(1).filter(|n| *n >= Self::LEAST)?;
        let took: Duration = *self.0.back()? - *self.0.front()?;
        let left = took.as_secs_f64() / steps as f64 * f64::from(pages);
        Some((left / 60.0).ceil() as u32)
    }
}

impl StoreSink {
    pub fn new(
        store: Store,
        rows: Rows,
        events: flume::Sender<AppEvent>,
        log: Arc<Log>,
        crashing: BlockedPages,
    ) -> Self {
        Self {
            store,
            rows,
            events,
            log,
            crashing,
            last: Vec::new(),
            blocked: None,
            dirty: BTreeSet::new(),
            full: Cell::new(false),
            pace: Pace::default(),
            listed: HashMap::new(),
            recognized: HashMap::new(),
            last_done: None,
            failures: 0,
        }
    }

    fn text(
        &self,
        f: impl FnOnce(&Connection) -> zbook_store::Result<()> + Send + 'static,
    ) -> SinkResult {
        self.store.text(f).recv().map_err(|e| self.not_written(e))
    }

    fn not_written(&self, e: Error) -> SinkError {
        self.full.set(e.is_disk_full());
        failed(e)
    }

    fn user<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> zbook_store::Result<T> + Send + 'static,
    ) -> Result<T, SinkError> {
        self.store.user(f).recv().map_err(|e| self.not_written(e))
    }

    /// Gửi hàng mới của một PDF tới mọi project đang có nó.
    fn tell(&mut self, id: DocId) -> zbook_store::Result<()> {
        self.listed.remove(&id);
        for (project, item) in self.rows.everywhere(id)? {
            (self.listed.entry(id)).or_insert_with(|| Listed::new(project, &item));
            let _ = self.events.send(AppEvent::Pdf { project, item });
        }
        Ok(())
    }

    fn jobs(&self, status: &Status) -> Jobs {
        // File không mở được thì hàng của nó tự nói, không phải việc đang chờ
        let docs = || status.docs.iter().filter(|d| !d.stuck);
        let left = |d: &DocProgress| d.pending + d.need_ocr;
        let pages = |d: &DocProgress| left(d) + d.ready + d.failed;
        let state = match &status.activity {
            Activity::Idle => JobState::Idle,
            Activity::Checking => JobState::Checking,
            Activity::Ocr | Activity::Paused => JobState::Ocr,
            Activity::WaitingForAi => JobState::WaitingForAi,
            Activity::Blocked(_) if self.full.get() => JobState::DiskFull,
            Activity::Blocked(why) => JobState::Blocked(why.clone().into()),
            Activity::OcrBlocked(why) => {
                let how = install::tesseract().map(strings::install_and_reopen);
                JobState::OcrBlocked(how.unwrap_or_else(|| strings::sentence(why)).into())
            }
        };
        let (rest, total) = docs().fold((0, 0), |(rest, total), d| {
            (rest + left(d), total + pages(d))
        });
        let listed = docs().filter(|d| pages(d) == 0 || left(d) + d.failed > 0);
        Jobs {
            part: (state != JobState::Idle && total > 0)
                .then_some(1.0 - rest as f32 / total as f32),
            state,
            paused: status.paused,
            docs: listed
                .filter_map(|d| {
                    let row = self.listed.get(&d.doc)?;
                    Some(DocJob {
                        id: d.doc,
                        project: row.project,
                        title: row.title.clone(),
                        busy: d.busy,
                        pages: pages(d),
                        pending: d.pending,
                        ocr: row.ocr.unwrap_or((0, d.need_ocr)),
                        failed: d.failed,
                        minutes: (self.pace.minutes(d.need_ocr))
                            .filter(|_| d.busy && d.pending == 0 && !status.paused),
                    })
                })
                .collect(),
            last_done: self.last_done.clone(),
            failures: self.failures,
        }
    }

    /// File vừa hết trang phải nhận dạng: tên và số trang đã nhận dạng trong phiên này.
    fn finished(&mut self, d: &DocProgress) -> Option<(SharedString, u32)> {
        if d.need_ocr + d.pending > 0 || d.stuck {
            return None;
        }
        let pages = self.recognized.remove(&d.doc)?;
        Some((self.listed.get(&d.doc)?.title.clone(), pages))
    }
}

fn failed(e: Error) -> SinkError {
    SinkError(e.to_string())
}

impl IngestSink for StoreSink {
    fn opened(&mut self, id: DocId, pages: &[PageSize]) -> SinkResult {
        let sizes: Vec<(f32, f32)> = pages.iter().map(|p| (p.width, p.height)).collect();
        let count = sizes.len() as u32;
        let hash = self
            .store
            .read(move |c| Ok(doc::get(c, id)?.ok_or(Error::NotFound("PDF"))?.hash))
            .recv()
            .map_err(failed)?;
        // `text.db` trước: đứt giữa chừng thì `doc` còn `checking`, lần sau mở lại và giữ nguyên trang đã có
        self.text(move |c| page::begin_doc(c, id, &hash, &sizes))?;
        self.user(move |c| doc::set_opened(c, id, count))?;
        self.rows.set_trouble(id, None);
        self.dirty.insert(id);
        Ok(())
    }

    fn outline(&mut self, id: DocId, items: &[OutlineItem]) -> SinkResult {
        // Không có mục lục thì ghi `[]`, để không hỏi lại mỗi lần mở app
        let json = serde_json::to_string(items).map_err(|e| SinkError(e.to_string()))?;
        self.text(move |c| page::set_outline(c, id, Some(&json)))
    }

    fn problem(&mut self, id: DocId, problem: &OpenProblem) -> SinkResult {
        let (state, why) = match problem {
            OpenProblem::PasswordRequired | OpenProblem::WrongPassword => (DocState::Locked, None),
            OpenProblem::Broken(why) => (DocState::Broken, Some(why.clone())),
            OpenProblem::Unsupported => (
                DocState::Broken,
                Some(strings::ENCRYPTION_UNSUPPORTED.into()),
            ),
            // Hàng tự báo "Thiếu file"
            OpenProblem::NotFound => {
                self.dirty.insert(id);
                return Ok(());
            }
            OpenProblem::Unreadable(why) => {
                self.log
                    .line(&format!("không đọc được PDF {}: {why}", id.0));
                (self.rows).set_trouble(id, Some(Trouble::Unreadable(why.clone())));
                self.dirty.insert(id);
                return Ok(());
            }
            // Chuyện của máy, không phải của file: thanh trạng thái báo
            OpenProblem::Runtime(why) => {
                self.log.line(&format!("PDFium: {why}"));
                return Ok(());
            }
        };
        self.user(move |c| doc::set_state(c, id, state, why.as_deref()))?;
        self.dirty.insert(id);
        Ok(())
    }

    fn page_ready(&mut self, doc: DocId, page: PageIx, content: PageContent) -> SinkResult {
        if content.source == TextSource::Ocr {
            self.pace.page(Instant::now());
            *self.recognized.entry(doc).or_default() += 1;
        }
        let content = page::PageContent {
            doc,
            page,
            source: match content.source {
                TextSource::Native => page::TextSource::Native,
                TextSource::Ocr => page::TextSource::Ocr,
            },
            text: content.text,
            geom: content.geom,
            quality: content.quality,
        };
        self.text(move |c| page::write_ready(c, &content))
    }

    fn page_needs_ocr(&mut self, doc: DocId, page: PageIx, reason: OcrReason) -> SinkResult {
        let reason = match reason {
            OcrReason::NoText => page::OcrReason::NoText,
            OcrReason::BrokenText => page::OcrReason::BrokenText,
        };
        self.text(move |c| page::need_ocr(c, doc, page, reason))
    }

    fn page_attempt_failed(
        &mut self,
        doc: DocId,
        page: PageIx,
        error: &str,
        gave_up: bool,
    ) -> SinkResult {
        self.failures += u32::from(gave_up);
        self.log
            .line(&format!("PDF {} trang {}: {error}", doc.0, page.display()));
        let error = error.to_owned();
        // Kho đếm cùng ngưỡng với worker nên tự biết lần nào là lần cuối
        self.text(move |c| page::record_failure(c, doc, page, &error).map(|_| ()))
    }

    fn page_crashed(&mut self, doc: DocId, page: PageIx) -> SinkResult {
        let times = self.user(move |c| doc::add_crash(c, doc, page))?;
        if times >= PAGE_MAX_CRASHES {
            self.crashing.add(doc, [page]);
        }
        Ok(())
    }

    fn language(&mut self, doc: DocId, lang: Lang) -> SinkResult {
        self.text(move |c| page::set_lang(c, doc, Some(lang)))
    }

    fn status(&mut self, status: &Status) {
        if status.ocr.is_empty() {
            self.pace.stop();
        }
        let mut changed = std::mem::take(&mut self.dirty);
        // Worker nhận việc rồi trả việc thì hàng của file chưa có gì mới
        let docs = status
            .docs
            .iter()
            .map(|d| DocProgress { busy: false, ..*d });
        let docs: Vec<_> = docs.collect();
        for d in &docs {
            if self.last.contains(d) {
                continue;
            }
            changed.insert(d.doc);
            if let Some(done) = self.finished(d) {
                self.last_done = Some(done);
            }
        }
        self.last = docs;
        for id in changed {
            if let Err(e) = self.tell(id) {
                self.log.line(&format!("báo trạng thái PDF {}: {e}", id.0));
            }
        }
        let blocked = match &status.activity {
            Activity::Blocked(why) | Activity::OcrBlocked(why) => Some(why.clone()),
            _ => None,
        };
        if blocked != self.blocked {
            if let Some(why) = &blocked {
                self.log.line(&format!("việc nền dừng: {why}"));
            }
            self.blocked = blocked;
        }
        let _ = self.events.send(AppEvent::Jobs(self.jobs(status)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_left_needs_a_few_pages_and_forgets_pauses() {
        let start = Instant::now();
        let mut pace = Pace::default();
        let work = |pace: &mut Pace, from: u64, pages: u64| {
            for i in 0..pages {
                pace.page(start + Duration::from_secs(from + i * 3));
            }
        };
        work(&mut pace, 0, 10);
        assert_eq!(pace.minutes(100), None);
        work(&mut pace, 30, 1);
        assert_eq!(pace.minutes(100), Some(5));
        assert_eq!(pace.minutes(1), Some(1));
        // Nghỉ một giờ rồi chạy tiếp: nhịp tính lại từ đầu
        pace.stop();
        work(&mut pace, 3600, 5);
        assert_eq!(pace.minutes(100), None);
        work(&mut pace, 3615, 100);
        assert_eq!(pace.minutes(100), Some(5));
    }
}
