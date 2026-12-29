//! Bản giả của [`LibraryService`] trong bộ nhớ, dữ liệu đúng như hình thiết kế. Dùng cho test, ảnh chụp và chạy thử
//! khung khi `zbook-store` chưa nối vào. Không đọc ghi đĩa.

use crate::model::progress::{Chapter, Passage, ProgressData, join};
use crate::model::reading::ReadPlace;
use crate::model::search::*;
use crate::service::*;
use anyhow::{Result, anyhow, bail};
use gpui::{App, SharedString, Task};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;
use zbook_core::anchor::{Anchor, LinkTarget, TextPos, to_markdown};
use zbook_core::query::Query;
use zbook_core::reading::ReadEvent;
use zbook_core::workspace::{TabKind, Target, Workspace, sort_key_between};
use zbook_core::{DocHash, DocId, FolderId, NoteId, PageIx, ProjectId};

/// 24/12/2026 09:00 UTC, để "Hôm qua" và "20 tháng 12" khớp hình.
pub const NOW_MS: i64 = 1_798_102_800_000;
const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;

struct Project {
    data: ProjectData,
    removed_pdfs: Vec<PdfItem>,
}

#[derive(Default)]
struct State {
    projects: Vec<Project>,
    settings: Settings,
    next_id: i64,
    calls: Vec<String>,
    recent: Vec<SharedString>,
    /// Trang không nhận dạng được chữ.
    failed: Vec<(DocId, PageIx)>,
    /// Số trang đã bỏ cuộc từ lúc mở app.
    failures: u32,
    paused: bool,
    /// Đoạn đã bấm "Đã rõ".
    cleared: Vec<i64>,
    /// Đoạn được đánh dấu còn vướng trong phiên này.
    marked: Vec<(DocId, StuckMark)>,
    attempts: Vec<Attempt>,
    /// Dữ liệu của giáo trình mà bản giả không giữ ở chỗ nào khác, xem [`LibraryService::book_data`].
    book: BookData,
}

pub struct MemoryLibrary {
    state: RefCell<State>,
    events: RefCell<Option<flume::Receiver<AppEvent>>>,
    sender: flume::Sender<AppEvent>,
    fail_next: RefCell<Option<String>>,
    search_ms: Cell<u64>,
    slow_open: RefCell<Option<flume::Receiver<()>>>,
    /// Đổi tên không bao giờ xong, như ổ mạng đang treo.
    pub stuck_rename: Cell<bool>,
    /// Ghi chú kèm đang có trình soạn, nên khối trích không được ghi thẳng vào file.
    pub companion_open: Cell<bool>,
    /// Khối trích đã ghi thẳng vào ghi chú kèm.
    pub appended: RefCell<Vec<String>>,
    /// Chữ của PDF đã khác: chỉ còn tìm được trang của đoạn trích.
    pub quote_lost: Cell<bool>,
    /// Nội dung mới của file vừa đổi đã là PDF này.
    pub same_as: Cell<Option<DocId>>,
    /// Ghi chú không vào được Thùng rác.
    pub untrashable: Cell<Option<NoteId>>,
    /// Số lần cửa sổ hỏi lại file trên đĩa.
    pub checks: Cell<u32>,
    /// Máy có Tesseract chưa.
    pub ocr: RefCell<OcrSetup>,
}

impl MemoryLibrary {
    /// Chưa có project nào.
    pub fn empty() -> Self {
        let (sender, events) = flume::unbounded();
        Self {
            state: RefCell::new(State {
                next_id: 100,
                ..State::default()
            }),
            events: RefCell::new(Some(events)),
            sender,
            fail_next: RefCell::new(None),
            search_ms: Cell::new(0),
            slow_open: RefCell::new(None),
            stuck_rename: Cell::new(false),
            companion_open: Cell::new(false),
            appended: RefCell::default(),
            quote_lost: Cell::new(false),
            same_as: Cell::new(None),
            untrashable: Cell::new(None),
            checks: Cell::new(0),
            ocr: RefCell::new(ocr_setup(OcrState::Missing)),
        }
    }

    /// Project "Xác suất" với 6 PDF, 4 ghi chú, và ba project khác trong menu.
    pub fn sample() -> Self {
        let this = Self::empty();
        *this.ocr.borrow_mut() = ocr_setup(OcrState::Ready);
        this.state.borrow_mut().book = sample_book();
        this.state.borrow_mut().projects = vec![
            sample_project(),
            small_project(
                2,
                "Giải tích 1",
                Some(NOW_MS - 3 * DAY_MS),
                &[("Giải tích 1", 200, 130), ("Bài tập giải tích", 50, 30)],
                false,
            ),
            small_project(
                3,
                "Học máy",
                Some(NOW_MS - 12 * DAY_MS),
                &[("Pattern Recognition", 700, 56)],
                false,
            ),
            small_project(4, "Tiếng Anh học thuật", None, &[], true),
        ];
        this
    }

    /// Như [`Self::sample`], chưa đọc trang nào.
    pub fn unread() -> Self {
        let this = Self::sample();
        for pdf in &mut this.state.borrow_mut().projects[0].data.pdfs {
            pdf.read.clear();
            pdf.last_page = None;
        }
        this
    }

    /// Nhận dạng chữ tới trang `done` của một PDF, và báo cho app. Tới trang cuối thì `failed` là các trang lỗi.
    pub fn recognize(&self, id: DocId, done: u32, failed: &[PageIx]) {
        let mut state = self.state.borrow_mut();
        state.failed = failed.iter().map(|page| (id, *page)).collect();
        state.failures += failed.len() as u32;
        let Ok(item) = state.doc(id) else { return };
        let total = item.page_count.unwrap_or(done);
        item.status = if done < total {
            DocStatus::Ocr { done, total }
        } else {
            DocStatus::Ready
        };
        let item = item.clone();
        let jobs = state.jobs();
        drop(state);
        self.send(AppEvent::Pdf {
            project: ProjectId(1),
            item,
        });
        self.send(AppEvent::Jobs(jobs));
    }

    /// Đổi cài đặt ban đầu trước khi mở app.
    pub fn with_settings(self, settings: Settings) -> Self {
        self.state.borrow_mut().settings = settings;
        self
    }

    /// Từ giờ mỗi lượt tìm mất chừng này, như kho thật.
    pub fn slow_search(&self, ms: u64) {
        self.search_ms.set(ms);
    }

    fn after_search<T: Send + 'static>(&self, found: Result<T>, cx: &App) -> Task<Result<T>> {
        let ms = self.search_ms.get();
        if ms == 0 {
            return Task::ready(found);
        }
        let timer = cx.background_executor().timer(Duration::from_millis(ms));
        cx.background_executor().spawn(async move {
            timer.await;
            found
        })
    }

    /// Lần gọi ghi kế tiếp trả về lỗi này.
    pub fn fail_next(&self, message: &str) {
        *self.fail_next.borrow_mut() = Some(message.to_owned());
    }

    /// Lần mở project kế tiếp chỉ xong khi có tin gửi vào kênh này.
    pub fn slow_open(&self) -> flume::Sender<()> {
        let (go, wait) = flume::unbounded();
        *self.slow_open.borrow_mut() = Some(wait);
        go
    }

    /// Giáo trình có chừng này ghi chú riêng.
    pub fn many_notes(&self, n: i64) {
        let note = |i| (NoteId(i), format!("Ghi chú {i}").into());
        self.state.borrow_mut().book.notes = (1..=n).map(note).collect();
    }

    /// Tên các hàm ghi đã được gọi, theo thứ tự.
    pub fn calls(&self) -> Vec<String> {
        self.state.borrow().calls.clone()
    }

    pub fn forget_calls(&self) {
        self.state.borrow_mut().calls.clear();
    }

    /// Các lần diễn đạt đã lưu.
    pub fn attempts(&self) -> Vec<Attempt> {
        self.state.borrow().attempts.clone()
    }

    /// Giả một sự kiện nền. Hàng PDF trong sự kiện cũng là hàng trong kho, như kho thật.
    pub fn send(&self, event: AppEvent) {
        if let AppEvent::Pdf { item, .. } = &event
            && let Ok(stored) = self.state.borrow_mut().doc(item.id)
        {
            stored.clone_from(item);
        }
        self.sender.send(event).ok();
    }

    pub fn project(&self, id: ProjectId) -> Option<ProjectData> {
        let state = self.state.borrow();
        let found = state.projects.iter().find(|p| p.data.summary.id == id)?;
        Some(found.data.clone())
    }

    fn write<T>(&self, call: &str, f: impl FnOnce(&mut State) -> Result<T>) -> Task<Result<T>> {
        if let Some(message) = self.fail_next.borrow_mut().take() {
            return Task::ready(Err(anyhow!(message)));
        }
        let mut state = self.state.borrow_mut();
        state.calls.push(call.to_owned());
        Task::ready(f(&mut state))
    }
}

impl State {
    /// Chỉ PDF đầu tiên còn trang chờ là đang được nhận dạng.
    fn jobs(&self) -> Jobs {
        let mut docs = Vec::new();
        for (project, pdf) in (self.projects.iter())
            .flat_map(|p| p.data.pdfs.iter().map(|pdf| (p.data.summary.id, pdf)))
        {
            let ocr = match pdf.status {
                DocStatus::Ocr { done, total } => (done, total),
                DocStatus::Queued => (0, pdf.page_count.unwrap_or(1)),
                _ => (0, 0),
            };
            let failed = self.failed.iter().filter(|(doc, _)| *doc == pdf.id).count() as u32;
            if ocr.1 == 0 && failed == 0 {
                continue;
            }
            docs.push(DocJob {
                id: pdf.id,
                project,
                title: pdf.title.clone(),
                busy: ocr.1 > 0 && docs.iter().all(|d: &DocJob| !d.busy),
                pages: pdf.page_count.unwrap_or(1),
                pending: 0,
                ocr,
                failed,
                minutes: None,
            });
        }
        let busy = docs.iter().find(|d| d.busy);
        Jobs {
            state: match busy {
                Some(_) => JobState::Ocr,
                None => JobState::Idle,
            },
            paused: self.paused,
            part: busy.map(|d| d.ocr.0 as f32 / d.ocr.1 as f32),
            docs,
            last_done: None,
            failures: self.failures,
        }
    }

    fn project(&mut self, id: ProjectId) -> Result<&mut Project> {
        self.projects
            .iter_mut()
            .find(|p| p.data.summary.id == id)
            .ok_or_else(|| anyhow!("không có project {}", id.0))
    }

    fn doc(&mut self, id: DocId) -> Result<&mut PdfItem> {
        self.projects
            .iter_mut()
            .flat_map(|p| p.data.pdfs.iter_mut())
            .find(|d| d.id == id)
            .ok_or_else(|| anyhow!("không có PDF {}", id.0))
    }

    fn arrange(
        &mut self,
        project: ProjectId,
        moves: Vec<Move>,
        drop: Option<FolderId>,
    ) -> Result<Arrangement> {
        let data = &mut self.project(project)?.data;
        for m in moves {
            match m.entry {
                Entry::Folder(id) => {
                    if let Some(f) = data.folders.iter_mut().find(|f| f.id == id) {
                        (f.parent, f.sort_key) = (m.to, m.key);
                    }
                }
                Entry::Item(ItemId::Pdf(id)) => {
                    if let Some(d) = data.pdfs.iter_mut().find(|d| d.id == id) {
                        (d.folder, d.sort_key) = (m.to, m.key);
                    }
                }
                Entry::Item(ItemId::Note(id)) => {
                    if let Some(n) = data.notes.iter_mut().find(|n| n.id == id) {
                        (n.folder, n.sort_key) = (m.to, m.key);
                    }
                }
            }
        }
        if let Some(gone) = drop
            && let Some(at) = data.folders.iter().position(|f| f.id == gone)
        {
            let up = data.folders.remove(at).parent;
            let folders = data.folders.iter_mut().map(|f| &mut f.parent);
            let pdfs = data.pdfs.iter_mut().map(|d| &mut d.folder);
            let notes = data.notes.iter_mut().map(|n| &mut n.folder);
            for at in folders.chain(pdfs).chain(notes) {
                if *at == Some(gone) {
                    *at = up;
                }
            }
        }
        data.rev += 1;
        let data = self.project(project)?.data();
        Ok(Arrangement {
            rev: data.rev,
            pdfs: (data.pdfs.into_iter())
                .map(|d| (d.id, d.folder, d.sort_key))
                .collect(),
            folders: data.folders,
            notes: data.notes,
            missed: Vec::new(),
        })
    }

    fn fresh_id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    fn summaries(&self) -> Vec<ProjectSummary> {
        self.projects.iter().map(|p| p.summary()).collect()
    }

    fn pdf_from_path(&mut self, path: &Path, sort_key: String) -> PdfItem {
        let title = stem(path);
        let id = DocId(self.fresh_id());
        PdfItem {
            id,
            link: link_of(id),
            old_links: Vec::new(),
            page_count: known_pages(&title),
            title,
            path: path.to_owned(),
            sort_key,
            folder: None,
            read: Vec::new(),
            skipped: Vec::new(),
            last_page: None,
            last_top: 0.0,
            last_zoom: None,
            status: DocStatus::Checking,
            finished: false,
            rev: 0,
        }
    }
}

impl Project {
    fn summary(&self) -> ProjectSummary {
        let (d, mut s) = (&self.data, self.data.summary.clone());
        s.pdf_count = d.pdfs.len();
        s.note_count = d.notes.len();
        s.read_pages = d.pdfs.iter().map(PdfItem::read_pages).sum();
        s.total_pages = d.pdfs.iter().filter_map(PdfItem::counted_pages).sum();
        s.books = d.pdfs.iter().take(SHELF_BOOKS).map(Book::from).collect();
        s
    }

    /// Khóa cho thứ mới thêm vào cây.
    fn next_key(&self) -> String {
        let d = &self.data;
        let folders = d.folders.iter().map(|f| f.sort_key.as_str());
        let pdfs = d.pdfs.iter().map(|d| d.sort_key.as_str());
        let notes = d.notes.iter().map(|n| n.sort_key.as_str());
        sort_key_between(folders.chain(pdfs).chain(notes).max(), None)
    }

    /// `None`, hoặc thư mục đã gỡ, là nơi nhận file mới loại này.
    fn place(&self, group: Group, folder: Option<FolderId>) -> Option<FolderId> {
        let known = |id: &FolderId| self.data.folders.iter().any(|f| f.id == *id);
        (folder.filter(known)).or(self.data.homes[group.index()].filter(known))
    }

    fn data(&self) -> ProjectData {
        let mut data = self.data.clone();
        data.summary = self.summary();
        data.pdfs.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
        data.notes.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
        data.folders.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
        data
    }
}

/// Phần nhận dạng chữ trên một máy Fedora.
pub fn ocr_setup(state: OcrState) -> OcrSetup {
    OcrSetup {
        state,
        install: Some("sudo dnf install tesseract tesseract-langpack-vie".into()),
    }
}

fn stem(path: &Path) -> SharedString {
    // Đường dẫn Windows trong dữ liệu mẫu cũng phải cắt đúng khi chạy trên Linux.
    let text = path.to_string_lossy();
    let name = text.rsplit(['/', '\\']).next().unwrap_or(&text);
    name.rsplit_once('.')
        .map_or(name, |(s, _)| s)
        .to_owned()
        .into()
}

fn parent(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    let mut parts = text.rsplit(['/', '\\']);
    parts.next();
    parts.next().filter(|s| !s.is_empty()).map(str::to_owned)
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Tên, số trang, các khoảng đã đọc, trang đang dở (đếm từ 1).
type Sample = (&'static str, u32, &'static [Range<u32>], Option<u32>);

const SAMPLE_PDFS: [Sample; 6] = [
    (
        "Giáo trình Xác suất",
        420,
        &[0..118, 120..142, 317..345],
        Some(142),
    ),
    ("Bài giảng tuần 5", 38, &[0..38], Some(38)),
    ("Probability notes", 212, &[0..30, 66..83], Some(47)),
    ("Bài tập có lời giải", 156, &[0..23], Some(23)),
    ("Đề thi các năm (scan)", 340, &[], None),
    ("Thống kê nhập môn", 288, &[], None),
];

fn known_pages(title: &str) -> Option<u32> {
    SAMPLE_PDFS.iter().find(|p| p.0 == title).map(|p| p.1)
}

/// Kho giả lấy `id` của PDF làm hash.
fn link_to(doc: DocId, (start, end): (TextPos, TextPos)) -> LinkTarget {
    LinkTarget {
        doc_prefix: doc.0.to_be_bytes(),
        start,
        end,
        text_rev: 1,
    }
}

/// Mấy chữ đầu của trang.
fn page_start(page: PageIx) -> (TextPos, TextPos) {
    (TextPos { page, ch: 0 }, TextPos { page, ch: 20 })
}

fn sample_progress() -> ProgressData {
    let mut at = 0;
    let chapters = [
        ("1. Không gian xác suất", 47),
        ("2. Biến ngẫu nhiên", 44),
        ("3. Phân phối đồng thời", 29),
        ("4. Kỳ vọng", 39),
        ("5. Bất đẳng thức", 28),
        ("6. Luật số lớn", 38),
        ("7. Định lý giới hạn trung tâm", 45),
        ("8. Xích Markov", 47),
        ("9. Quá trình Poisson", 52),
        ("Phụ lục", 22),
        ("Lời giải chọn lọc", 29),
    ]
    .map(|(title, pages)| {
        let start = at;
        at += pages;
        Chapter {
            title: title.into(),
            pages: start..at,
        }
    });
    let stuck = [
        (
            1,
            142,
            "Xét kết quả lần tung đầu tiên, ta có E[N] = 1 + ½ · E[N]",
        ),
        (
            1,
            71,
            "Khi n lớn và np không đổi, phân phối nhị thức tiến về phân phối Poisson",
        ),
        (
            4,
            23,
            "Tính số lần gieo trung bình bằng cách xét kết quả lần gieo đầu tiên",
        ),
    ];
    let said = [
        (
            1,
            142,
            "Khi biết Y thì mình tính trung bình X trong nhóm đó.",
        ),
        (
            1,
            31,
            "Biết biến cố này xảy ra mà xác suất biến cố kia không đổi thì hai cái độc lập.",
        ),
        (
            2,
            12,
            "Phương sai đo độ tản quanh trung bình, không phải quanh số 0.",
        ),
    ];
    // Chỗ còn lại cho đủ 22 đoạn như hình: 14 ở giáo trình, 6 ở bài giảng, 2 ở Probability notes
    let rest = [2, 9, 48, 55, 60, 66, 92, 101, 122, 126, 131, 320]
        .map(|page| (1, page))
        .into_iter()
        .chain([3, 7, 18, 25, 30].map(|page| (2, page)))
        .chain([14, 70].map(|page| (3, page)))
        .map(|(doc, page)| (doc, page, "Đoạn mình đã nói lại bằng lời của mình."));
    let passage = |id: usize, doc, page: u32| Passage {
        id: id as i64 + 1,
        doc: DocId(doc),
        page: PageIx(page - 1),
        link: link_to(DocId(doc), page_start(PageIx(page - 1))),
        text: SharedString::default(),
        said: None,
        stuck: false,
    };
    let passages = (stuck.into_iter().enumerate())
        .map(|(i, (doc, page, text))| Passage {
            text: text.into(),
            stuck: true,
            ..passage(i, doc, page)
        })
        .chain(
            (said.into_iter().chain(rest).enumerate()).map(|(i, (doc, page, words))| Passage {
                said: Some(words.into()),
                ..passage(i + stuck.len(), doc, page)
            }),
        )
        .collect();
    ProgressData {
        chapters: vec![(DocId(1), chapters.into())],
        passages,
    }
}

/// Chữ mẫu: file (theo tên), trang đếm từ 1 (0 là ghi chú), mục chứa đoạn, đoạn chữ.
const SAMPLE_TEXT: [(&str, u32, &str, &str); 21] = [
    (
        "Giáo trình Xác suất",
        142,
        "",
        "4.3 Kỳ vọng có điều kiện. Cho hai biến ngẫu nhiên rời rạc X và Y. Khi y thay đổi, giá trị này cũng thay đổi. Vì vậy, kỳ vọng có điều kiện E[X | Y] là một biến ngẫu nhiên.",
    ),
    (
        "Giáo trình Xác suất",
        145,
        "",
        "Tính chất tháp của kỳ vọng có điều kiện khi thêm thông tin.",
    ),
    (
        "Giáo trình Xác suất",
        147,
        "",
        "Phương sai có điều kiện định nghĩa qua kỳ vọng có điều kiện.",
    ),
    (
        "Giáo trình Xác suất",
        151,
        "",
        "Bài tập: tính kỳ vọng có điều kiện của tổng hai con xúc xắc.",
    ),
    (
        "Giáo trình Xác suất",
        71,
        "",
        "Khi n lớn và np không đổi, phân phối nhị thức tiến về phân phối Poisson.",
    ),
    (
        "Bài giảng tuần 5",
        14,
        "",
        "Kỳ vọng có điều kiện là trung bình của X trong nhóm Y = y.",
    ),
    (
        "Bài giảng tuần 5",
        21,
        "",
        "Dự báo tốt nhất theo sai số bình phương là kỳ vọng có điều kiện.",
    ),
    (
        "Bài tập có lời giải",
        23,
        "",
        "Tuần 5. Kỳ vọng có điều kiện",
    ),
    (
        "Bài tập có lời giải",
        31,
        "",
        "Dùng kỳ vọng có điều kiện theo lần gieo đầu tiên.",
    ),
    (
        "Bài tập có lời giải",
        40,
        "",
        "Điều kiện để kỳ vọng tồn tại là tổng hội tụ tuyệt đối.",
    ),
    (
        "Đề thi các năm (scan)",
        57,
        "",
        "Câu 2 (2 điểm). Tính kỳ vọng có điều kiện của X khi biết Y.",
    ),
    (
        "Đề thi các năm (scan)",
        91,
        "mờ",
        "Câu 3. Tinh ky vong co điều kiên cua X khi biết Y",
    ),
    // Hai trang này chỉ tìm được khi nhận dạng tới nơi
    (
        "Đề thi các năm (scan)",
        178,
        "",
        "Tính kỳ vọng có điều kiện của tổng.",
    ),
    (
        "Đề thi các năm (scan)",
        184,
        "",
        "Câu 1. Nêu định nghĩa kỳ vọng có điều kiện.",
    ),
    (
        "Probability notes",
        47,
        "",
        "The conditional expectation E[X | Y] is a random variable.",
    ),
    (
        "Thống kê nhập môn",
        12,
        "",
        "Độ lệch chuẩn đo mức phân tán quanh trung bình.",
    ),
    (
        "Kỳ vọng có điều kiện",
        0,
        "Kỳ vọng có điều kiện",
        "Kỳ vọng có điều kiện là một biến ngẫu nhiên, không phải một số.",
    ),
    (
        "Kỳ vọng có điều kiện",
        0,
        "Ví dụ",
        "Xét kết quả lần tung đầu tiên rồi dùng kỳ vọng có điều kiện.",
    ),
    (
        "Các phân phối hay gặp",
        0,
        "Poisson",
        "Phân phối Poisson đếm số lần xảy ra trong một khoảng.",
    ),
    (
        "Câu hỏi chưa rõ",
        0,
        "Tuần 5",
        "Vì sao kỳ vọng có điều kiện lại là biến ngẫu nhiên?",
    ),
    (
        "Giải tích 1",
        30,
        "",
        "Đạo hàm và điều kiện khả vi. Giá trị kỳ vọng được dùng ở chương sau.",
    ),
];

/// Số chỗ trả về ngay cho mỗi file; phần còn lại qua `search_more`.
const SAMPLE_PER_DOC: usize = 3;

impl State {
    /// Mọi nhóm khớp trong phạm vi, chưa cắt bớt và chưa lọc loại file.
    fn found(&self, request: &SearchRequest, all_terms: bool) -> Vec<HitGroup> {
        let mut projects: Vec<&Project> = self.projects.iter().collect();
        projects.sort_by_key(|p| p.data.summary.id != request.project);
        if request.scope != SearchScope::All {
            projects.truncate(1);
        }
        let mut out = Vec::new();
        for project in projects {
            let data = &project.data;
            let pdfs = data.pdfs.iter().map(|d| {
                let recognized = match d.status {
                    DocStatus::Ocr { done, .. } => done,
                    _ => u32::MAX,
                };
                (ItemId::Pdf(d.id), &d.title, recognized)
            });
            let notes = data.notes.iter().map(|n| (ItemId::Note(n.id), &n.title, 0));
            for (item, title, recognized) in pdfs.chain(notes) {
                if matches!(request.scope, SearchScope::File(one) if one != item) {
                    continue;
                }
                let mut hits = Vec::new();
                for (file, page, heading, text) in SAMPLE_TEXT {
                    if file != title.as_ref() || item.is_pdf() != (page > 0) || page > recognized {
                        continue;
                    }
                    let found = request.query.find_in(text);
                    let phrase = found.iter().any(|h| h.phrase);
                    let every = request.query.terms.iter().all(|t| {
                        let one = zbook_core::query::Query::parse(&t.fold);
                        !one.find_in(text).is_empty()
                    });
                    if found.is_empty() || phrase == all_terms || (all_terms && !every) {
                        continue;
                    }
                    let count = if all_terms { 1 } else { found.len() };
                    hits.extend((0..count).map(|focus| SearchHit {
                        heading: (page == 0).then(|| heading.into()),
                        blurry: page > 0 && !heading.is_empty(),
                        ..search_hit(text, &found, focus, PageIx::from_display(page))
                    }));
                }
                if !hits.is_empty() {
                    out.push(HitGroup {
                        project: data.summary.id,
                        project_name: data.summary.name.clone(),
                        item,
                        title: title.clone(),
                        all_terms,
                        total: hits.len() as u32,
                        hits,
                    });
                }
            }
        }
        out
    }
}

/// `n` khóa thứ tự liên tiếp.
fn keys(n: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(n);
    for _ in 0..n {
        let key = sort_key_between(out.last().map(String::as_str), None);
        out.push(key);
    }
    out
}

/// Thay cho hash của file: số của PDF.
fn link_of(id: DocId) -> [u8; 8] {
    id.0.to_be_bytes()
}

fn sample_book() -> BookData {
    BookData {
        highlights: 12,
        stuck: 3,
        attempts: 5,
        turns: 8,
        notes: vec![
            (NoteId(1), "Kỳ vọng có điều kiện".into()),
            (NoteId(3), "Luật số lớn".into()),
        ],
        kept_notes: vec!["Các phân phối hay gặp".into()],
        elsewhere: vec!["Giải tích 1".into()],
        ..BookData::default()
    }
}

fn sample_project() -> Project {
    let folder = PathBuf::from("Documents/Zbook/Xác suất");
    let pdfs: Vec<PdfItem> = SAMPLE_PDFS
        .iter()
        .zip(keys(SAMPLE_PDFS.len()))
        .enumerate()
        .map(|(i, ((title, pages, read, last), sort_key))| PdfItem {
            id: DocId(i as i64 + 1),
            link: link_of(DocId(i as i64 + 1)),
            old_links: Vec::new(),
            title: (*title).into(),
            path: PathBuf::from(format!("D:/Tài liệu/{title}.pdf")),
            sort_key,
            folder: None,
            page_count: Some(*pages),
            read: read.to_vec(),
            skipped: Vec::new(),
            last_page: last.and_then(PageIx::from_display),
            last_top: 0.0,
            last_zoom: None,
            status: if i == 4 {
                DocStatus::Ocr {
                    done: 128,
                    total: 340,
                }
            } else {
                DocStatus::Ready
            },
            finished: false,
            rev: 0,
        })
        .collect();
    let notes: Vec<NoteItem> = [
        ("Kỳ vọng có điều kiện", NOW_MS - 11 * HOUR_MS),
        ("Các phân phối hay gặp", NOW_MS - 4 * DAY_MS),
        ("Luật số lớn", NOW_MS - 9 * DAY_MS),
        ("Câu hỏi chưa rõ", NOW_MS - 12 * HOUR_MS),
    ]
    .into_iter()
    // Ghi chú đứng sau PDF trong cùng một thứ tự
    .zip(keys(SAMPLE_PDFS.len() + 4).split_off(SAMPLE_PDFS.len()))
    .enumerate()
    .map(|(i, ((title, modified_ms), sort_key))| NoteItem {
        id: NoteId(i as i64 + 1),
        title: title.into(),
        path: folder.join(format!("{title}.md")),
        sort_key,
        folder: None,
        modified_ms,
    })
    .collect();

    // Bố cục lần trước: giáo trình và bài tập (xem trước) bên trái, ghi chú bên phải đang focus.
    let mut workspace = Workspace::default();
    workspace.open(TabKind::Pdf(DocId(1)), Target::Focused, false);
    workspace.open(TabKind::Pdf(DocId(4)), Target::Focused, true);
    if let Some(first) = workspace.panes().first().map(|p| p.tabs[0].id) {
        workspace.activate(first);
    }
    workspace.open(TabKind::Note(NoteId(1)), Target::Other, false);

    let pdf = |n| ItemId::Pdf(DocId(n));
    let note = |n| ItemId::Note(NoteId(n));
    Project {
        data: ProjectData {
            rev: 0,
            summary: ProjectSummary {
                id: ProjectId(1),
                name: "Xác suất".into(),
                folder,
                folder_missing: false,
                pdf_count: 0,
                note_count: 0,
                read_pages: 0,
                total_pages: 0,
                opened_ms: Some(NOW_MS - 11 * HOUR_MS),
                books: Vec::new(),
            },
            pdfs,
            notes,
            folders: Vec::new(),
            expressed: 22,
            layout: SavedLayout {
                workspace,
                split: crate::theme::metrics::SPLIT_PDF_NOTE,
                filter: None,
                open_folders: Vec::new(),
                recent: vec![
                    note(1),
                    pdf(4),
                    pdf(1),
                    pdf(3),
                    note(4),
                    pdf(2),
                    note(2),
                    note(3),
                    pdf(5),
                    pdf(6),
                ],
            },
            last_session: Some(LastSession {
                at_ms: YESTERDAY_2240_MS,
                heading: Some("4.3 Kỳ vọng có điều kiện".into()),
            }),
            homes: [None; 2],
            notice: None,
        },
        removed_pdfs: Vec::new(),
    }
}

/// 23/12/2026 22:40 UTC.
const YESTERDAY_2240_MS: i64 = NOW_MS - 10 * HOUR_MS - 20 * 60_000;

#[cfg(test)]
pub fn sample_pdf(pages: u32, read: &[Range<u32>]) -> PdfItem {
    PdfItem {
        id: DocId(1),
        link: link_of(DocId(1)),
        old_links: Vec::new(),
        title: "Mẫu".into(),
        path: PathBuf::from("mau.pdf"),
        sort_key: "a".to_owned(),
        folder: None,
        page_count: Some(pages),
        read: read.to_vec(),
        skipped: Vec::new(),
        last_page: None,
        last_top: 0.0,
        last_zoom: None,
        status: DocStatus::Ready,
        finished: false,
        rev: 0,
    }
}

fn small_project(
    id: i64,
    name: &str,
    opened_ms: Option<i64>,
    pdfs: &[(&str, u32, u32)],
    folder_missing: bool,
) -> Project {
    let pdfs = pdfs
        .iter()
        .zip(keys(pdfs.len()))
        .enumerate()
        .map(|(i, (&(title, pages, read), sort_key))| PdfItem {
            id: DocId(id * 10 + i as i64),
            link: link_of(DocId(id * 10 + i as i64)),
            old_links: Vec::new(),
            title: title.to_owned().into(),
            path: PathBuf::from(format!("D:/Tài liệu/{title}.pdf")),
            sort_key,
            folder: None,
            page_count: Some(pages),
            read: vec![0..read],
            skipped: Vec::new(),
            last_page: PageIx::from_display(read),
            last_top: 0.0,
            last_zoom: None,
            status: DocStatus::Ready,
            finished: false,
            rev: 0,
        })
        .collect();
    Project {
        data: ProjectData {
            rev: 0,
            summary: ProjectSummary {
                id: ProjectId(id),
                name: name.to_owned().into(),
                folder: PathBuf::from("Documents/Zbook").join(name),
                folder_missing,
                pdf_count: 0,
                note_count: 0,
                read_pages: 0,
                total_pages: 0,
                opened_ms,
                books: Vec::new(),
            },
            pdfs,
            notes: Vec::new(),
            folders: Vec::new(),
            expressed: 0,
            layout: SavedLayout::default(),
            last_session: None,
            homes: [None; 2],
            notice: None,
        },
        removed_pdfs: Vec::new(),
    }
}

impl LibraryService for MemoryLibrary {
    fn now(&self) -> jiff::Zoned {
        let at = jiff::Timestamp::from_millisecond(NOW_MS).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
        at.to_zoned(jiff::tz::TimeZone::UTC)
    }

    fn startup(&self, _: &App) -> Task<Result<Startup>> {
        let state = self.state.borrow();
        Task::ready(Ok(Startup {
            projects: state.summaries(),
            settings: state.settings.clone(),
            jobs: state.jobs(),
            notice: None,
        }))
    }

    fn events(&self) -> Option<flume::Receiver<AppEvent>> {
        self.events.borrow_mut().take()
    }

    fn projects(&self, _: &App) -> Task<Result<Vec<ProjectSummary>>> {
        Task::ready(Ok(self.state.borrow().summaries()))
    }

    fn check_ocr(&self, _: &App) -> Task<OcrSetup> {
        self.state.borrow_mut().calls.push("check_ocr".to_owned());
        Task::ready(self.ocr.borrow().clone())
    }

    fn open_project(&self, id: ProjectId, cx: &App) -> Task<Result<ProjectData>> {
        let mut state = self.state.borrow_mut();
        state.calls.push("open_project".to_owned());
        let last = state
            .projects
            .iter()
            .filter_map(|p| p.data.summary.opened_ms);
        let now = last.max().map_or(NOW_MS, |at| (at + 1).max(NOW_MS));
        if let Ok(project) = state.project(id) {
            project.data.summary.opened_ms = Some(now);
        }
        let project = state.project(id).map(|p| p.data());
        match self.slow_open.borrow_mut().take() {
            Some(go) => cx.background_executor().spawn(async move {
                go.recv_async().await.ok();
                project
            }),
            None => Task::ready(project),
        }
    }

    fn note_folder(
        &self,
        project_name: &str,
        chosen: Option<PathBuf>,
        _: &App,
    ) -> Task<Result<NoteFolder>> {
        let state = self.state.borrow();
        let display = chosen.as_ref().map_or_else(
            || format!("Documents\\Zbook\\{project_name}"),
            |p| p.display().to_string(),
        );
        let path = chosen.unwrap_or_else(|| Path::new("Documents/Zbook").join(project_name));
        let existing_notes = state
            .projects
            .iter()
            .find(|p| p.data.summary.folder == path)
            .map_or(0, |p| p.data.notes.len());
        Task::ready(Ok(NoteFolder {
            display: display.into(),
            path,
            existing_notes,
        }))
    }

    fn preview_import(&self, paths: Vec<PathBuf>, _: &App) -> Task<Result<ImportPreview>> {
        let (pdfs, skipped): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| is_pdf(p));
        let mut parents: Vec<_> = pdfs.iter().map(|p| parent(p)).collect();
        parents.dedup();
        let suggested_name = match &parents[..] {
            [Some(one)] => Some(one.clone().into()),
            _ => None,
        };
        let pdfs = pdfs
            .into_iter()
            .map(|path| {
                let title = stem(&path);
                ImportFile {
                    page_count: known_pages(&title),
                    title,
                    path,
                }
            })
            .collect();
        Task::ready(Ok(ImportPreview {
            pdfs,
            skipped,
            suggested_name,
        }))
    }

    fn create_project(&self, new: NewProject, _: &App) -> Task<Result<ProjectData>> {
        self.write("create_project", |state| {
            let mut project = small_project(state.fresh_id(), &new.name, Some(NOW_MS), &[], false);
            for name in [crate::strings::PDF_FOLDER, crate::strings::NOTES_FOLDER] {
                let (id, sort_key) = (FolderId(state.fresh_id()), project.next_key());
                project.data.folders.push(FolderItem {
                    id,
                    parent: None,
                    name: name.into(),
                    path: new.folder.join(name),
                    sort_key,
                });
                project.data.layout.open_folders.push(id);
            }
            let ids: Vec<_> = project.data.folders.iter().map(|f| Some(f.id)).collect();
            project.data.homes = [ids[0], ids[1]];
            project.data.summary.folder = new.folder;
            for path in new.pdfs.iter().filter(|p| is_pdf(p)) {
                let mut item = state.pdf_from_path(path, project.next_key());
                item.folder = ids[0];
                project.data.pdfs.push(item);
            }
            let data = project.data();
            state.projects.insert(0, project);
            Ok(data)
        })
    }

    fn adopt_project(&self, folder: PathBuf, cx: &App) -> Task<Result<ProjectData>> {
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.create_project(
            NewProject {
                name,
                folder,
                pdfs: Vec::new(),
            },
            cx,
        )
    }

    fn rename_project(&self, id: ProjectId, name: String, _: &App) -> Task<Result<()>> {
        self.write("rename_project", |s| {
            s.project(id)?.data.summary.name = name.into();
            Ok(())
        })
    }

    fn remove_project(&self, id: ProjectId, _: &App) -> Task<Result<()>> {
        self.write("remove_project", |s| {
            s.projects.retain(|p| p.data.summary.id != id);
            Ok(())
        })
    }

    fn add_pdfs(
        &self,
        project: ProjectId,
        paths: Vec<PathBuf>,
        folder: Option<FolderId>,
        _: &App,
    ) -> Task<Result<AddReport>> {
        self.write("add_pdfs", |s| {
            let mut report = AddReport::default();
            for path in paths {
                if !is_pdf(&path) {
                    report.skipped.push(path);
                    continue;
                }
                let title = stem(&path);
                let pdfs = &s.project(project)?.data.pdfs;
                if let Some(old) = pdfs.iter().find(|d| d.path == path || d.title == title) {
                    report.duplicates.push(old.id);
                    continue;
                }
                let p = s.project(project)?;
                let (key, folder) = (p.next_key(), p.place(Group::Pdf, folder));
                let mut item = s.pdf_from_path(&path, key);
                item.folder = folder;
                s.project(project)?.data.pdfs.push(item.clone());
                report.added.push(item);
            }
            Ok(report)
        })
    }

    fn remove_pdf(&self, project: ProjectId, id: DocId, _: &App) -> Task<Result<()>> {
        self.write("remove_pdf", |s| {
            let p = s.project(project)?;
            let at = p.data.pdfs.iter().position(|d| d.id == id);
            let at = at.ok_or_else(|| anyhow!("không có PDF {}", id.0))?;
            let item = p.data.pdfs.remove(at);
            p.removed_pdfs.push(item);
            Ok(())
        })
    }

    fn restore_pdf(&self, project: ProjectId, id: DocId, _: &App) -> Task<Result<()>> {
        self.write("restore_pdf", |s| {
            let p = s.project(project)?;
            let at = p.removed_pdfs.iter().position(|d| d.id == id);
            let at = at.ok_or_else(|| anyhow!("không có PDF {}", id.0))?;
            let item = p.removed_pdfs.remove(at);
            p.data.pdfs.push(item);
            Ok(())
        })
    }

    fn relocate_pdf(
        &self,
        project: ProjectId,
        id: DocId,
        path: PathBuf,
        _: &App,
    ) -> Task<Result<PdfItem>> {
        self.write("relocate_pdf", |s| {
            s.project(project)?;
            let item = s.doc(id)?;
            item.path = path;
            item.status = DocStatus::Ready;
            Ok(item.clone())
        })
    }

    fn replace_pdf(&self, project: ProjectId, id: DocId, _: &App) -> Task<Result<PdfItem>> {
        let same_as = self.same_as.get();
        self.write("replace_pdf", |s| {
            if let Some(kept) = same_as {
                s.project(project)?.data.pdfs.retain(|p| p.id != id);
                return s.doc(kept).cloned();
            }
            let item = s.doc(id)?;
            item.old_links.push(item.link);
            item.link[0] += 1;
            item.status = DocStatus::Ready;
            Ok(item.clone())
        })
    }

    fn check_files(&self) {
        self.checks.set(self.checks.get() + 1);
    }

    fn mark_pages(&self, _: ProjectId, marks: Vec<Mark>, _: &App) -> Task<Result<Vec<PdfItem>>> {
        self.write("mark_pages", |s| {
            let mut docs: Vec<DocId> = Vec::new();
            for Mark { doc, pages, mark } in marks {
                s.doc(doc)?.mark(&pages, mark);
                if !docs.contains(&doc) {
                    docs.push(doc);
                }
            }
            docs.into_iter().map(|id| s.doc(id).cloned()).collect()
        })
    }

    fn record_reading(
        &self,
        _: ProjectId,
        events: Vec<ReadEvent>,
        _: &App,
    ) -> Task<Result<Vec<PdfItem>>> {
        self.write("record_reading", |s| {
            let mut out = Vec::new();
            for event in events {
                if let ReadEvent::PageBecameRead { doc, page }
                | ReadEvent::PageHeard { doc, page } = event
                {
                    let item = s.doc(doc)?;
                    item.mark(&(page.0..page.0 + 1), PageMark::Read);
                    out.push(item.clone());
                }
            }
            Ok(out)
        })
    }

    fn save_place(&self, _: ProjectId, place: ReadPlace, _: &App) -> Task<Result<Vec<PdfItem>>> {
        self.write("save_place", |s| {
            let item = s.doc(place.doc)?;
            item.last_page = Some(place.page);
            item.last_top = place.top;
            item.last_zoom = place.zoom;
            Ok(vec![item.clone()])
        })
    }

    fn mark_finished(
        &self,
        _: ProjectId,
        id: DocId,
        finished: bool,
        _: &App,
    ) -> Task<Result<Vec<PdfItem>>> {
        self.write("mark_finished", |s| {
            let item = s.doc(id)?;
            item.finished = finished;
            Ok(vec![item.clone()])
        })
    }

    fn create_note(
        &self,
        project: ProjectId,
        title: String,
        folder: Option<FolderId>,
        _: &App,
    ) -> Task<Result<NoteItem>> {
        self.write("create_note", |s| {
            let id = NoteId(s.fresh_id());
            let p = s.project(project)?;
            let folder = p.place(Group::Note, folder);
            let item = NoteItem {
                id,
                path: p.data.summary.folder.join(format!("{title}.md")),
                title: title.into(),
                sort_key: p.next_key(),
                folder,
                modified_ms: NOW_MS,
            };
            p.data.notes.push(item.clone());
            Ok(item)
        })
    }

    fn companion_note(&self, project: ProjectId, doc: DocId, cx: &App) -> Task<Result<NoteItem>> {
        let (title, folder) = {
            let mut state = self.state.borrow_mut();
            match state.doc(doc) {
                Ok(d) => (crate::strings::companion_title(&d.title), d.folder),
                Err(e) => return Task::ready(Err(e)),
            }
        };
        let data = self.project(project);
        // Như bản thật: PDF còn trong nơi của PDF thì ghi chú về nơi của ghi chú
        let shelved = data.as_ref().is_some_and(|p| p.homes[0] == folder);
        let folder = folder.filter(|_| !shelved);
        let existing = data.and_then(|p| p.notes.into_iter().find(|n| n.title.as_ref() == title));
        match existing {
            Some(note) => Task::ready(Ok(note)),
            None => self.create_note(project, title, folder, cx),
        }
    }

    fn excerpt(
        &self,
        _: ProjectId,
        id: DocId,
        (start, end): (TextPos, TextPos),
        _: &App,
    ) -> Task<Result<Excerpt>> {
        self.write("excerpt", |s| {
            let item = s.doc(id)?;
            let mut hash = [0; 32];
            hash[..8].copy_from_slice(&id.0.to_be_bytes());
            let anchor = Anchor {
                doc: DocHash(hash),
                start,
                end,
                text_rev: 1,
                quote: "Đoạn vừa trích.".into(),
                before: String::new(),
                after: String::new(),
            };
            item.read = join(&item.read, &(start.page.0..end.page.0 + 1));
            Ok(Excerpt {
                block: to_markdown(&anchor, &item.title),
                changed: vec![item.clone()],
            })
        })
    }

    fn quote_to_companion(
        &self,
        project: ProjectId,
        doc: DocId,
        block: String,
        cx: &App,
    ) -> Task<Result<Quoted>> {
        let note = self.companion_note(project, doc, cx);
        let written = !self.companion_open.get();
        if written {
            self.appended.borrow_mut().push(block);
        }
        cx.background_executor().spawn(async move {
            let note = note.await?;
            Ok(Quoted { note, written })
        })
    }

    fn quote_source(
        &self,
        link: LinkTarget,
        _: String,
        _: &App,
    ) -> Task<Result<Option<QuoteSource>>> {
        let doc = DocId(i64::from_be_bytes(link.doc_prefix));
        let known = self.state.borrow_mut().doc(doc).is_ok();
        Task::ready(Ok(known.then(|| QuoteSource {
            doc,
            page: link.start.page,
            passage: (!self.quote_lost.get()).then_some((link.start, link.end)),
        })))
    }

    fn book_data(&self, _: ProjectId, doc: DocId, _: &App) -> Task<Result<BookData>> {
        let mut state = self.state.borrow_mut();
        let mut data = if doc == DocId(1) {
            state.book.clone()
        } else {
            BookData::default()
        };
        Task::ready(state.doc(doc).map(|pdf| {
            data.read_pages = pdf.read_pages();
            data.progress = pdf.last_page.is_some();
            data
        }))
    }

    fn clear_book(
        &self,
        project: ProjectId,
        doc: DocId,
        what: BookClear,
        _: &App,
    ) -> Task<Result<BookCleared>> {
        let stays = self.untrashable.get();
        self.write("clear_book", |s| {
            let book = &mut s.book;
            if what.marks {
                (book.highlights, book.stuck) = (0, 0);
                s.marked.retain(|(d, _)| *d != doc);
            }
            if what.ai {
                (book.attempts, book.turns) = (0, 0);
                s.attempts.retain(|a| a.doc != doc);
            }
            let (missed, trashed): (Vec<_>, Vec<_>) =
                (what.notes.into_iter()).partition(|id| Some(*id) == stays);
            book.notes.retain(|(id, _)| !trashed.contains(id));
            let notes = &mut s.project(project)?.data.notes;
            let missed = (notes.iter().filter(|n| missed.contains(&n.id)))
                .map(|n| n.title.clone())
                .collect();
            notes.retain(|n| !trashed.contains(&n.id));
            let item = s.doc(doc)?;
            if what.progress {
                item.read.clear();
                item.skipped.clear();
                item.last_page = None;
                item.finished = false;
            }
            Ok(BookCleared {
                item: Some(item.clone()),
                trashed,
                missed,
                expressed: if what.ai { 0 } else { 22 },
            })
        })
    }

    fn trash_note(&self, project: ProjectId, id: NoteId, _: &App) -> Task<Result<()>> {
        self.write("trash_note", |s| {
            s.project(project)?.data.notes.retain(|n| n.id != id);
            Ok(())
        })
    }

    fn rename_item(
        &self,
        project: ProjectId,
        item: ItemId,
        name: String,
        cx: &App,
    ) -> Task<Result<()>> {
        if self.stuck_rename.get() {
            return cx.background_executor().spawn(std::future::pending());
        }
        self.write("rename_item", |s| {
            match item {
                ItemId::Pdf(id) => s.doc(id)?.title = name.into(),
                ItemId::Note(id) => {
                    let notes = &mut s.project(project)?.data.notes;
                    if notes.iter().any(|n| n.id != id && n.title.as_ref() == name) {
                        bail!("Đã có ghi chú tên “{name}”");
                    }
                    if let Some(note) = notes.iter_mut().find(|n| n.id == id) {
                        note.title = name.into();
                    }
                }
            }
            Ok(())
        })
    }

    fn create_folder(
        &self,
        project: ProjectId,
        new: NewFolder,
        _: &App,
    ) -> Task<Result<(FolderId, Arrangement)>> {
        self.write("create_folder", |s| {
            let id = new.id.unwrap_or(FolderId(s.fresh_id()));
            let p = s.project(project)?;
            let key = new.key.unwrap_or_else(|| p.next_key());
            let data = &mut p.data;
            let taken = |name: &str| {
                let siblings = data.folders.iter().filter(|f| f.parent == new.parent);
                siblings.into_iter().any(|f| f.name.as_ref() == name)
            };
            let name = (1..)
                .map(|n| match n {
                    1 => new.name.clone(),
                    n => format!("{} ({n})", new.name),
                })
                .find(|name| !taken(name))
                .unwrap_or_default();
            data.folders.push(FolderItem {
                id,
                parent: new.parent,
                path: data.summary.folder.join(&name),
                name: name.into(),
                sort_key: key,
            });
            let moves = new.entries.into_iter().map(|m| Move { to: Some(id), ..m });
            Ok((id, s.arrange(project, moves.collect(), None)?))
        })
    }

    fn rename_folder(
        &self,
        project: ProjectId,
        id: FolderId,
        name: String,
        _: &App,
    ) -> Task<Result<Arrangement>> {
        self.write("rename_folder", |s| {
            let folders = &mut s.project(project)?.data.folders;
            if folders
                .iter()
                .any(|f| f.id != id && f.name.as_ref() == name)
            {
                bail!("Đã có thư mục tên “{name}”");
            }
            if let Some(f) = folders.iter_mut().find(|f| f.id == id) {
                f.name = name.into();
            }
            s.arrange(project, Vec::new(), None)
        })
    }

    fn move_entries(
        &self,
        project: ProjectId,
        moves: Vec<Move>,
        drop: Option<FolderId>,
        _: &App,
    ) -> Task<Result<Arrangement>> {
        self.write("move_entries", |s| s.arrange(project, moves, drop))
    }

    fn progress(&self, project: ProjectId, _: &App) -> Task<Result<ProgressData>> {
        (self.state.borrow_mut().calls).push("progress".to_owned());
        if project != ProjectId(1) {
            return Task::ready(Ok(ProgressData::default()));
        }
        let mut data = sample_progress();
        let state = self.state.borrow();
        if state.projects[0].summary().read_pages == 0 {
            data.passages.clear();
        }
        let added = |id: i64, doc, span: (TextPos, TextPos), said: Option<&str>| Passage {
            id,
            doc,
            page: span.0.page,
            link: link_to(doc, span),
            text: "Đoạn vừa chọn".into(),
            said: said.map(|s| s.to_owned().into()),
            stuck: said.is_none(),
        };
        let marked = state.marked.iter();
        data.passages
            .extend(marked.map(|(doc, m)| added(m.id, *doc, (m.start, m.end), None)));
        let attempts = state.attempts.iter().zip(1..);
        data.passages
            .extend(attempts.map(|(a, id)| added(-id, a.doc, a.span, Some(&a.said))));
        for passage in &mut data.passages {
            passage.stuck &= !state.cleared.contains(&passage.id);
        }
        Task::ready(Ok(data))
    }

    fn mark_stuck(
        &self,
        doc: DocId,
        (start, end): (TextPos, TextPos),
        quote: String,
        _: &App,
    ) -> Task<Result<i64>> {
        self.write("mark_stuck", |s| {
            let ch = start.ch + quote.chars().count() as u32;
            let end = if quote.is_empty() {
                end
            } else {
                TextPos { ch, ..start }
            };
            let same = |m: &&(DocId, StuckMark)| m.0 == doc && (m.1.start, m.1.end) == (start, end);
            if let Some((_, old)) = s.marked.iter().find(same) {
                s.cleared.retain(|id| *id != old.id);
                return Ok(old.id);
            }
            s.next_id += 1;
            let id = s.next_id;
            let mark = StuckMark {
                id,
                start,
                end,
                quote,
            };
            s.marked.push((doc, mark));
            Ok(id)
        })
    }

    fn stuck(&self, doc: DocId, _: &App) -> Task<Result<Vec<StuckMark>>> {
        let state = self.state.borrow();
        let marks = (state.marked.iter())
            .filter(|(d, m)| *d == doc && !state.cleared.contains(&m.id))
            .map(|(_, m)| m.clone());
        Task::ready(Ok(marks.collect()))
    }

    fn save_attempt(&self, _: ProjectId, attempt: Attempt, _: &App) -> Task<Result<SavedAttempt>> {
        self.write("save_attempt", |s| {
            s.attempts.push(attempt);
            Ok(SavedAttempt {
                id: s.attempts.len() as i64,
                expressed: 22 + s.attempts.len() as u32,
            })
        })
    }

    fn set_stuck(&self, passage: i64, stuck: bool, _: &App) -> Task<Result<()>> {
        self.write("set_stuck", |s| {
            s.cleared.retain(|id| *id != passage);
            if !stuck {
                s.cleared.push(passage);
            }
            Ok(())
        })
    }

    fn search(&self, request: SearchRequest, cx: &App) -> Task<Result<SearchResults>> {
        let state = self.state.borrow();
        let mut groups = state.found(&request, false);
        if request.step == SearchStep::Ranked && !request.query.exact {
            groups.extend(state.found(&request, true));
        }
        let filtered_out = (groups.iter())
            .filter(|g| !request.kind.takes(g.item))
            .map(|g| g.total)
            .sum();
        groups.retain(|g| request.kind.takes(g.item));
        for group in &mut groups {
            group.hits.truncate(SAMPLE_PER_DOC);
        }
        let current = (state.projects.iter()).find(|p| p.data.summary.id == request.project);
        let pending_pages = (current.iter().flat_map(|p| &p.data.pdfs))
            .map(|d| match d.status {
                DocStatus::Ocr { done, total } => total - done,
                _ => 0,
            })
            .sum();
        let found = SearchResults {
            groups,
            filtered_out,
            pending_pages,
            failed: state.failed.clone(),
            rebuilding: false,
        };
        self.after_search(Ok(found), cx)
    }

    fn search_more(
        &self,
        request: SearchRequest,
        key: GroupKey,
        offset: usize,
        _: &App,
    ) -> Task<Result<Vec<SearchHit>>> {
        let groups = self.state.borrow().found(&request, key.1);
        let group = groups.into_iter().find(|g| g.key() == key);
        Task::ready(Ok(
            group.map_or(Vec::new(), |g| g.hits.into_iter().skip(offset).collect())
        ))
    }

    fn recent_searches(&self, _: &App) -> Task<Result<Vec<SharedString>>> {
        Task::ready(Ok(self.state.borrow().recent.clone()))
    }

    fn remember_search(&self, query: String, _: &App) -> Task<Result<()>> {
        self.write("remember_search", |s| {
            s.recent.retain(|q| q.as_ref() != query);
            s.recent.insert(0, query.into());
            Ok(())
        })
    }

    fn find_in_file(&self, item: ItemId, query: Query, cx: &App) -> Task<Result<Vec<HitPos>>> {
        let state = self.state.borrow();
        let owner = (state.projects.iter()).find(|p| match item {
            ItemId::Pdf(id) => p.data.pdfs.iter().any(|d| d.id == id),
            ItemId::Note(id) => p.data.notes.iter().any(|n| n.id == id),
        });
        let Some(owner) = owner else {
            return Task::ready(Err(anyhow!("không có file này")));
        };
        let request = SearchRequest {
            project: owner.data.summary.id,
            query,
            kind: KindFilter::All,
            scope: SearchScope::File(item),
            step: SearchStep::First,
        };
        let groups = state.found(&request, false).into_iter();
        let mut hits: Vec<HitPos> = groups.flat_map(|g| g.hits).map(|h| h.place()).collect();
        hits.sort_by_key(|h| (h.page, h.at));
        self.after_search(Ok(hits), cx)
    }

    fn forget_search(&self, query: Option<String>, _: &App) -> Task<Result<()>> {
        self.write("forget_search", |s| {
            match query {
                Some(query) => s.recent.retain(|q| q.as_ref() != query),
                None => s.recent.clear(),
            }
            Ok(())
        })
    }

    fn pause_ocr(&self, paused: bool, _: &App) -> Task<Result<()>> {
        let done = self.write("pause_ocr", |state| {
            state.paused = paused;
            Ok(())
        });
        let jobs = self.state.borrow().jobs();
        self.send(AppEvent::Jobs(jobs));
        done
    }

    fn retry_jobs(&self) {
        let mut state = self.state.borrow_mut();
        state.calls.push("retry_jobs".to_owned());
        let jobs = state.jobs();
        drop(state);
        self.send(AppEvent::Jobs(jobs));
    }

    fn retry_pages(&self, doc: DocId, _: &App) -> Task<Result<()>> {
        let done = self.write("retry_pages", |state| {
            state.failed.retain(|(id, _)| *id != doc);
            Ok(())
        });
        let jobs = self.state.borrow().jobs();
        self.send(AppEvent::Jobs(jobs));
        done
    }

    fn failed_pages(&self, doc: DocId, _: &App) -> Task<Result<Vec<FailedPage>>> {
        let state = self.state.borrow();
        let failed = state.failed.iter().filter(|(id, _)| *id == doc);
        Task::ready(Ok(failed
            .map(|&(_, page)| FailedPage {
                page,
                why: crate::strings::PAGE_TOO_SLOW.into(),
            })
            .collect()))
    }

    fn save_layout(&self, project: ProjectId, layout: SavedLayout, _: &App) -> Task<Result<()>> {
        let mut state = self.state.borrow_mut();
        Task::ready(state.project(project).map(|p| p.data.layout = layout))
    }

    fn save_settings(&self, settings: Settings, _: &App) -> Task<Result<()>> {
        self.write("save_settings", |state| {
            state.settings = settings;
            Ok(())
        })
    }
}
