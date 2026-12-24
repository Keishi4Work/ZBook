//! Ghi kết quả của worker vào kho và báo giao diện. Chạy trên luồng `ingest`.

use super::rows::Rows;
use crate::log::Log;
use crate::pdf::BlockedPages;
use std::collections::BTreeSet;
use std::sync::Arc;
use zbook_core::text::quality::Lang;
use zbook_core::tuning::PAGE_MAX_CRASHES;
use zbook_core::{DocId, PageIx};
use zbook_ingest::{
    Activity, DocProgress, IngestSink, OcrReason, OpenProblem, PageContent, SinkError, SinkResult,
    Status, TextSource,
};
use zbook_pdf::{OutlineItem, PageSize};
use zbook_platform::install;
use zbook_store::doc::DocState;
use zbook_store::{Connection, Error, Store, doc, page};
use zbook_ui::service::{AppEvent, JobStatus};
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
        }
    }

    fn text(
        &self,
        f: impl FnOnce(&Connection) -> zbook_store::Result<()> + Send + 'static,
    ) -> SinkResult {
        self.store.text(f).recv().map_err(failed)
    }

    fn user<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Connection) -> zbook_store::Result<T> + Send + 'static,
    ) -> Result<T, SinkError> {
        self.store.user(f).recv().map_err(failed)
    }

    /// Gửi hàng mới của một PDF tới mọi project đang có nó.
    fn tell(&self, id: DocId) -> zbook_store::Result<()> {
        for (project, item) in self.rows.everywhere(id)? {
            let _ = self.events.send(AppEvent::Pdf { project, item });
        }
        Ok(())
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
                self.rows.set_trouble(id, Some(why.clone()));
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
        _: bool,
    ) -> SinkResult {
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
        let mut changed = std::mem::take(&mut self.dirty);
        for d in &status.docs {
            if !self.last.contains(d) {
                changed.insert(d.doc);
            }
        }
        self.last.clone_from(&status.docs);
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
        let _ = self.events.send(AppEvent::Jobs(jobs(status)));
    }
}

/// Dòng ở chân sidebar. Phần trăm tính trên các file đang có trong hàng đợi.
fn jobs(status: &Status) -> JobStatus {
    let sum = |f: fn(&DocProgress) -> u32| status.docs.iter().map(f).sum::<u32>();
    let done = sum(|d| d.ready + d.failed);
    let total = done + sum(|d| d.pending + d.need_ocr);
    let mut detail = None;
    let label = match &status.activity {
        Activity::Idle => {
            return JobStatus {
                label: strings::JOB_IDLE.into(),
                detail,
                progress: None,
            };
        }
        Activity::Checking => strings::JOB_CHECKING.into(),
        Activity::Ocr => strings::JOB_OCR.into(),
        Activity::WaitingForAi => strings::JOB_WAITING_AI.into(),
        Activity::Paused => strings::JOB_PAUSED.into(),
        Activity::Blocked(why) => {
            detail = Some(why.clone().into());
            strings::JOB_BLOCKED.into()
        }
        Activity::OcrBlocked(why) => {
            let how = install::tesseract().map(strings::install_and_reopen);
            detail = Some(how.unwrap_or_else(|| why.clone()).into());
            strings::JOB_OCR_BLOCKED.into()
        }
    };
    JobStatus {
        label,
        detail,
        progress: (total > 0).then_some(done as f32 / total as f32),
    }
}
