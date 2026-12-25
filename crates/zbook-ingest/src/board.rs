//! Trạng thái mọi file trong bộ nhớ và việc nên làm tiếp. Không I/O, không đồng hồ.

use crate::protocol::OpenProblem;
use crate::schedule::{AHEAD, View, next_ocr};
use crate::sink::{DocProgress, PageState};
use std::path::PathBuf;
use zbook_core::tuning::PAGE_MAX_TRIES;
use zbook_core::{DocId, PageIx};

/// Số trang trích chữ mỗi lượt gửi (07 mục 5.1).
const EXTRACT_BATCH: usize = 16;
/// Đủ chữ để đoán ngôn ngữ của cả file.
const LANG_SAMPLE: usize = 6_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownPage {
    pub state: PageState,
    pub tries: u32,
}

/// Một file cần xử lý, dựng từ kho.
#[derive(Clone, Debug)]
pub struct DocJob {
    pub doc: DocId,
    pub path: PathBuf,
    pub password: Option<String>,
    /// Trạng thái từng trang đã có trong kho, theo thứ tự trang. Rỗng: file chưa mở lần nào.
    pub pages: Vec<KnownPage>,
    pub want_outline: bool,
    pub want_language: bool,
    /// Kho đang coi file là hỏng: phải mở lại được đã, kể cả khi mọi trang đã đọc xong.
    pub recheck: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Open(DocId),
    Extract(DocId, Vec<PageIx>),
    Ocr(DocId, PageIx),
}

impl Job {
    pub fn doc(&self) -> DocId {
        match self {
            Self::Open(d) | Self::Extract(d, _) | Self::Ocr(d, _) => *d,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Page {
    state: PageState,
    tries: u32,
    /// Đang nằm trong tay một worker.
    taken: bool,
}

impl From<KnownPage> for Page {
    fn from(k: KnownPage) -> Self {
        Self {
            state: k.state,
            tries: k.tries,
            taken: false,
        }
    }
}

pub(crate) struct Entry {
    pub path: PathBuf,
    pub password: Option<String>,
    pub want_outline: bool,
    recheck: bool,
    opening: bool,
    open_deaths: u32,
    problem: Option<OpenProblem>,
    pages: Vec<Page>,
    /// Chữ gom lại để đoán ngôn ngữ; `None` khi đã đoán hoặc không cần.
    sample: Option<String>,
}

#[derive(Default)]
pub(crate) struct Board {
    /// Theo thứ tự trong project.
    docs: Vec<(DocId, Entry)>,
    views: Vec<View>,
}

impl Board {
    /// File đã có thì chỉ cập nhật đường dẫn, mật khẩu và cho mở lại.
    pub fn add(&mut self, job: DocJob) {
        if let Some(e) = self.get_mut(job.doc) {
            e.path = job.path;
            e.password = job.password.or(e.password.take());
            e.recheck |= job.recheck;
            e.unblock();
            return;
        }
        let entry = Entry {
            path: job.path,
            password: job.password,
            want_outline: job.want_outline,
            recheck: job.recheck,
            opening: false,
            open_deaths: 0,
            problem: None,
            pages: job.pages.into_iter().map(Page::from).collect(),
            sample: job.want_language.then(String::new),
        };
        self.docs.push((job.doc, entry));
    }

    /// File khóa đang làm dở mà nhận lại đúng mật khẩu cũ, như khi mở thêm một tab của nó. File không khóa thì luôn mở
    /// lại: nó được xin lại vì vừa chỉ sang chỗ khác hay vừa cắm lại ổ.
    pub fn has(&self, job: &DocJob) -> bool {
        self.get(job.doc).is_some_and(|e| {
            let same = job.password.is_some() && job.password == e.password && job.path == e.path;
            same && e.problem.is_none() && !job.recheck
        })
    }

    pub fn remove(&mut self, doc: DocId) {
        self.docs.retain(|(d, _)| *d != doc);
        self.views.retain(|v| v.doc != doc);
    }

    pub fn get(&self, doc: DocId) -> Option<&Entry> {
        self.docs.iter().find(|(d, _)| *d == doc).map(|(_, e)| e)
    }

    pub fn get_mut(&mut self, doc: DocId) -> Option<&mut Entry> {
        self.docs
            .iter_mut()
            .find(|(d, _)| *d == doc)
            .map(|(_, e)| e)
    }

    pub fn set_views(&mut self, views: Vec<View>) {
        self.views = views;
    }

    pub fn set_order(&mut self, order: &[DocId]) {
        self.docs
            .sort_by_key(|(d, _)| order.iter().position(|o| o == d).unwrap_or(usize::MAX));
    }

    /// Việc kế tiếp. Trích chữ rẻ hơn OCR nhiều và làm file tìm được ngay, nên chỉ nhường cho vài trang OCR quanh chỗ
    /// đang đọc.
    pub fn next_job(&self, can_ocr: bool) -> Option<Job> {
        // Người dùng vừa bấm "Thử mở lại" và đang chờ
        let mut waiting = self.docs.iter().filter(|(_, e)| e.recheck && e.usable());
        if let Some((doc, _)) = waiting.next() {
            return Some(Job::Open(*doc));
        }
        for v in &self.views {
            if let Some(job) = self.get(v.doc).and_then(|e| e.text_job(v.doc, v.page)) {
                return Some(job);
            }
        }
        let ocr = can_ocr.then(|| self.next_ocr()).flatten();
        if let Some((doc, page)) = ocr.filter(|&(doc, page)| self.near_view(doc, page)) {
            return Some(Job::Ocr(doc, page));
        }
        self.docs
            .iter()
            .find_map(|(d, e)| e.text_job(*d, PageIx(0)))
            .or(ocr.map(|(doc, page)| Job::Ocr(doc, page)))
    }

    fn next_ocr(&self) -> Option<(DocId, PageIx)> {
        let order: Vec<DocId> = self.docs.iter().map(|(d, _)| *d).collect();
        let waiting = self
            .docs
            .iter()
            .filter(|(_, e)| e.usable() && !e.recheck)
            .flat_map(|(d, e)| {
                let pages = e.pages.iter().enumerate();
                pages
                    .filter(|(_, p)| p.state == PageState::NeedOcr && !p.taken)
                    .map(|(i, _)| (*d, PageIx(i as u32)))
            });
        next_ocr(waiting, &self.views, &order)
    }

    fn near_view(&self, doc: DocId, page: PageIx) -> bool {
        self.views
            .iter()
            .any(|v| v.doc == doc && (v.page.0..=v.page.0 + AHEAD).contains(&page.0))
    }

    /// Còn trang chờ OCR ở file dùng được không.
    pub fn ocr_left(&self) -> bool {
        self.next_ocr().is_some()
    }

    pub fn begin(&mut self, job: &Job) {
        self.mark(job, true);
    }

    /// Việc đã kết thúc, dù ra kết quả hay không. Trang nào chưa có kết quả thì quay lại hàng chờ.
    pub fn end(&mut self, job: &Job) {
        self.mark(job, false);
    }

    fn mark(&mut self, job: &Job, taken: bool) {
        let Some(e) = self.get_mut(job.doc()) else {
            return;
        };
        let one;
        let pages: &[PageIx] = match job {
            Job::Open(_) => {
                e.opening = taken;
                return;
            }
            Job::Extract(_, pages) => pages,
            Job::Ocr(_, page) => {
                one = [*page];
                &one
            }
        };
        for p in pages {
            if let Some(p) = e.pages.get_mut(p.0 as usize) {
                p.taken = taken;
            }
        }
    }

    pub fn progress(&self) -> Vec<DocProgress> {
        self.docs
            .iter()
            .map(|&(doc, ref e)| {
                let count = |s| e.pages.iter().filter(|p| p.state == s).count() as u32;
                DocProgress {
                    doc,
                    pending: count(PageState::Pending),
                    need_ocr: count(PageState::NeedOcr),
                    ready: count(PageState::Ready),
                    failed: count(PageState::Failed),
                    busy: e.opening || e.pages.iter().any(|p| p.taken),
                    stuck: e.problem.is_some(),
                }
            })
            .collect()
    }
}

impl Entry {
    fn usable(&self) -> bool {
        self.problem.is_none() && !self.opening
    }

    /// Mở file nếu chưa biết có mấy trang, không thì trích chữ từ `from` trở đi rồi vòng lại đầu file.
    fn text_job(&self, doc: DocId, from: PageIx) -> Option<Job> {
        if !self.usable() {
            return None;
        }
        if self.pages.is_empty() || self.recheck {
            return Some(Job::Open(doc));
        }
        let n = self.pages.len();
        let start = (from.0 as usize).min(n);
        let batch: Vec<PageIx> = (start..n)
            .chain(0..start)
            .filter(|&i| self.pages[i].state == PageState::Pending && !self.pages[i].taken)
            .take(EXTRACT_BATCH)
            .map(|i| PageIx(i as u32))
            .collect();
        (!batch.is_empty()).then_some(Job::Extract(doc, batch))
    }

    /// Đã có đúng chừng này trang trong kho chưa.
    pub fn knows(&self, pages: usize) -> bool {
        self.pages.len() == pages && !self.recheck
    }

    pub fn opened(&mut self, pages: usize) {
        self.open_deaths = 0;
        self.recheck = false;
        if !self.knows(pages) {
            self.pages = vec![
                Page {
                    state: PageState::Pending,
                    tries: 0,
                    taken: false
                };
                pages
            ];
        }
    }

    pub fn block(&mut self, problem: OpenProblem) {
        self.problem = Some(problem);
    }

    pub fn unblock(&mut self) {
        self.problem = None;
        self.open_deaths = 0;
    }

    /// Worker chết ngay lúc mở file. Trả về `true` khi đủ số lần để coi là file hỏng.
    pub fn died_opening(&mut self) -> bool {
        self.open_deaths += 1;
        self.open_deaths >= PAGE_MAX_TRIES
    }

    pub fn set_state(&mut self, page: PageIx, state: PageState) {
        if let Some(p) = self.pages.get_mut(page.0 as usize) {
            p.state = state;
            p.tries = 0;
        }
    }

    /// Lần làm hỏng này có phải lần cuối không.
    pub fn would_give_up(&self, page: PageIx) -> bool {
        self.pages
            .get(page.0 as usize)
            .is_none_or(|p| p.tries + 1 >= PAGE_MAX_TRIES)
    }

    pub fn attempt_failed(&mut self, page: PageIx) {
        let gave_up = self.would_give_up(page);
        if let Some(p) = self.pages.get_mut(page.0 as usize) {
            p.tries += 1;
            if gave_up {
                p.state = PageState::Failed;
            }
        }
    }

    /// "Thử lại": đưa trang lỗi về đầu quy trình. `None`: mọi trang lỗi.
    pub fn retry(&mut self, page: Option<PageIx>) {
        for (i, p) in self.pages.iter_mut().enumerate() {
            if p.state == PageState::Failed && page.is_none_or(|w| w.0 as usize == i) {
                *p = Page {
                    state: PageState::Pending,
                    tries: 0,
                    taken: p.taken,
                };
            }
        }
    }

    /// Gom chữ. Trả về mẫu khi đã đủ dài hoặc file đã xong; mỗi file chỉ trả về một lần.
    pub fn sample(&mut self, text: &str) -> Option<String> {
        let sample = self.sample.as_mut()?;
        if sample.len() < LANG_SAMPLE {
            sample.push_str(text);
        }
        let done = self
            .pages
            .iter()
            .all(|p| matches!(p.state, PageState::Ready | PageState::Failed));
        if sample.len() >= LANG_SAMPLE || done {
            self.sample.take()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PageState::*;

    fn job(doc: i64, states: &[PageState]) -> DocJob {
        DocJob {
            doc: DocId(doc),
            path: PathBuf::new(),
            password: None,
            pages: states
                .iter()
                .map(|&state| KnownPage { state, tries: 0 })
                .collect(),
            want_outline: false,
            want_language: false,
            recheck: false,
        }
    }

    fn pages(range: impl IntoIterator<Item = u32>) -> Vec<PageIx> {
        range.into_iter().map(PageIx).collect()
    }

    fn view(doc: i64, page: u32) -> View {
        View {
            doc: DocId(doc),
            page: PageIx(page),
        }
    }

    /// Làm hết mọi việc theo thứ tự, coi như việc nào cũng thành công.
    fn play(board: &mut Board, can_ocr: bool) -> Vec<Job> {
        let mut done = Vec::new();
        while let Some(job) = board.next_job(can_ocr) {
            board.begin(&job);
            let e = board.get_mut(job.doc()).unwrap();
            match &job {
                Job::Open(_) => e.opened(2),
                Job::Extract(_, p) => p.iter().for_each(|&p| e.set_state(p, Ready)),
                Job::Ocr(_, p) => e.set_state(*p, Ready),
            }
            board.end(&job);
            done.push(job);
            assert!(done.len() < 1000, "không bao giờ hết việc");
        }
        done
    }

    #[test]
    fn extracts_in_batches_from_the_viewed_page() {
        let mut b = Board::default();
        b.add(job(1, &[Pending; 40]));
        b.set_views(vec![view(1, 30)]);
        let got = play(&mut b, true);
        assert_eq!(
            got,
            [
                Job::Extract(DocId(1), pages((30..40).chain(0..6))),
                Job::Extract(DocId(1), pages((30..30).chain(6..22))),
                Job::Extract(DocId(1), pages(22..30)),
            ]
        );
    }

    #[test]
    fn nearby_ocr_beats_other_files_but_distant_ocr_waits() {
        let mut b = Board::default();
        b.add(job(2, &[]));
        b.add(job(1, &[NeedOcr; 8]));
        b.set_views(vec![view(1, 1)]);
        let got = play(&mut b, true);
        let ocr = |p| Job::Ocr(DocId(1), PageIx(p));
        let mut want = [1, 2, 3, 4, 5, 6].map(ocr).to_vec();
        want.extend([
            Job::Open(DocId(2)),
            Job::Extract(DocId(2), pages(0..2)),
            ocr(7),
            ocr(0),
        ]);
        assert_eq!(got, want);
    }

    #[test]
    fn closed_gate_still_extracts() {
        let mut b = Board::default();
        b.add(job(1, &[NeedOcr, Pending]));
        assert_eq!(play(&mut b, false), [Job::Extract(DocId(1), pages([1]))]);
        assert!(b.ocr_left());
    }

    #[test]
    fn finished_pages_are_never_redone() {
        let mut b = Board::default();
        b.add(job(1, &[Ready, NeedOcr, Failed, Ready]));
        assert_eq!(play(&mut b, true), [Job::Ocr(DocId(1), PageIx(1))]);
        // Kho đã có đủ trang: mở lại không xóa gì.
        b.get_mut(DocId(1)).unwrap().opened(4);
        assert_eq!(play(&mut b, true), []);
        b.get_mut(DocId(1)).unwrap().retry(None);
        assert_eq!(play(&mut b, true), [Job::Extract(DocId(1), pages([2]))]);
    }

    #[test]
    fn taken_pages_are_not_given_twice() {
        let mut b = Board::default();
        b.add(job(1, &[NeedOcr, NeedOcr]));
        let first = b.next_job(true).unwrap();
        b.begin(&first);
        let second = b.next_job(true).unwrap();
        b.begin(&second);
        assert_ne!(first, second);
        assert_eq!(b.next_job(true), None);
        b.end(&first);
        assert_eq!(b.next_job(true), Some(first));
    }

    #[test]
    fn two_failures_give_up() {
        let mut b = Board::default();
        b.add(job(1, &[NeedOcr]));
        let e = b.get_mut(DocId(1)).unwrap();
        assert!(!e.would_give_up(PageIx(0)));
        e.attempt_failed(PageIx(0));
        assert!(e.would_give_up(PageIx(0)));
        e.attempt_failed(PageIx(0));
        assert_eq!(b.next_job(true), None);
        assert_eq!(b.progress()[0].failed, 1);
    }

    #[test]
    fn locked_file_waits_for_password() {
        let mut b = Board::default();
        b.add(job(1, &[]));
        b.get_mut(DocId(1))
            .unwrap()
            .block(OpenProblem::PasswordRequired);
        assert_eq!(b.next_job(true), None);
        b.add(DocJob {
            password: Some("x".into()),
            ..job(1, &[])
        });
        assert_eq!(b.next_job(true), Some(Job::Open(DocId(1))));
        assert_eq!(b.get(DocId(1)).unwrap().password.as_deref(), Some("x"));
        // Nhận lại đúng mật khẩu đó thì trang đang làm không phải bỏ
        let with = |password: Option<&str>| DocJob {
            password: password.map(Into::into),
            ..job(1, &[])
        };
        assert!(b.has(&with(Some("x"))) && !b.has(&with(Some("y"))) && !b.has(&with(None)));
    }

    /// File hỏng mà mọi trang đã đọc xong: vẫn mở lại để biết còn hỏng không, và không đọc lại trang nào.
    #[test]
    fn a_broken_file_is_opened_before_anything_else() {
        let mut b = Board::default();
        b.add(job(2, &[Pending]));
        b.set_views(vec![view(2, 0)]);
        b.add(DocJob {
            recheck: true,
            ..job(1, &[Ready, NeedOcr])
        });
        assert_eq!(b.next_job(true), Some(Job::Open(DocId(1))));
        let e = b.get_mut(DocId(1)).unwrap();
        assert!(!e.knows(2), "kho phải được báo là file mở được");
        e.opened(2);
        b.set_views(vec![view(1, 0)]);
        assert_eq!(b.next_job(true), Some(Job::Ocr(DocId(1), PageIx(1))));
        assert_eq!(b.progress()[1].ready, 1);
    }

    #[test]
    fn language_sample_comes_once() {
        let mut b = Board::default();
        b.add(DocJob {
            want_language: true,
            ..job(1, &[Pending, Pending])
        });
        let e = b.get_mut(DocId(1)).unwrap();
        e.set_state(PageIx(0), Ready);
        assert_eq!(e.sample("một"), None);
        e.set_state(PageIx(1), Ready);
        assert_eq!(e.sample(" hai").as_deref(), Some("một hai"));
        assert_eq!(e.sample("ba"), None);
    }
}
