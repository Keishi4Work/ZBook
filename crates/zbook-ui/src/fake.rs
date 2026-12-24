//! Bản giả của [`LibraryService`] trong bộ nhớ, dữ liệu đúng như hình thiết kế. Dùng cho test, ảnh chụp và chạy thử
//! khung khi `zbook-store` chưa nối vào. Không đọc ghi đĩa.

use crate::service::*;
use anyhow::{Result, anyhow, bail};
use gpui::{App, SharedString, Task};
use std::cell::RefCell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use zbook_core::workspace::{TabKind, Target, Workspace, sort_key_between};
use zbook_core::{DocId, NoteId, PageIx, ProjectId};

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
}

pub struct MemoryLibrary {
    state: RefCell<State>,
    events: RefCell<Option<flume::Receiver<AppEvent>>>,
    sender: flume::Sender<AppEvent>,
    fail_next: RefCell<Option<String>>,
    slow_open: RefCell<Option<flume::Receiver<()>>>,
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
            slow_open: RefCell::new(None),
        }
    }

    /// Project "Xác suất" với 6 PDF, 4 ghi chú, và ba project khác trong menu.
    pub fn sample() -> Self {
        let this = Self::empty();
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

    /// Đổi cài đặt ban đầu trước khi mở app.
    pub fn with_settings(self, settings: Settings) -> Self {
        self.state.borrow_mut().settings = settings;
        self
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

    /// Tên các hàm ghi đã được gọi, theo thứ tự.
    pub fn calls(&self) -> Vec<String> {
        self.state.borrow().calls.clone()
    }

    pub fn send(&self, event: AppEvent) {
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

    fn fresh_id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    fn summaries(&self) -> Vec<ProjectSummary> {
        self.projects.iter().map(|p| p.summary()).collect()
    }

    fn pdf_from_path(&mut self, path: &Path, after: Option<&str>) -> PdfItem {
        let title = stem(path);
        PdfItem {
            id: DocId(self.fresh_id()),
            page_count: known_pages(&title),
            title,
            path: path.to_owned(),
            sort_key: sort_key_between(after, None),
            read: Vec::new(),
            last_page: None,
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
        s.total_pages = d.pdfs.iter().filter_map(|p| p.page_count).sum();
        s
    }

    fn data(&self) -> ProjectData {
        let mut data = self.data.clone();
        data.summary = self.summary();
        data.pdfs.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
        data.notes.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
        data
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
    ("Giáo trình Xác suất", 420, &[0..142, 172..198], Some(142)),
    ("Bài giảng tuần 5", 38, &[0..38], Some(38)),
    ("Probability notes", 212, &[0..30, 66..83], Some(47)),
    ("Bài tập có lời giải", 156, &[0..23], Some(23)),
    ("Đề thi các năm (scan)", 340, &[], None),
    ("Thống kê nhập môn", 288, &[], None),
];

fn known_pages(title: &str) -> Option<u32> {
    SAMPLE_PDFS.iter().find(|p| p.0 == title).map(|p| p.1)
}

fn keys(n: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(n);
    for _ in 0..n {
        let key = sort_key_between(out.last().map(String::as_str), None);
        out.push(key);
    }
    out
}

fn sample_project() -> Project {
    let folder = PathBuf::from("Documents/Zbook/Xác suất");
    let pdfs: Vec<PdfItem> = SAMPLE_PDFS
        .iter()
        .zip(keys(SAMPLE_PDFS.len()))
        .enumerate()
        .map(|(i, ((title, pages, read, last), sort_key))| PdfItem {
            id: DocId(i as i64 + 1),
            title: (*title).into(),
            path: PathBuf::from(format!("D:/Tài liệu/{title}.pdf")),
            sort_key,
            page_count: Some(*pages),
            read: read.to_vec(),
            last_page: last.and_then(PageIx::from_display),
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
    .zip(keys(4))
    .enumerate()
    .map(|(i, ((title, modified_ms), sort_key))| NoteItem {
        id: NoteId(i as i64 + 1),
        title: title.into(),
        path: folder.join(format!("{title}.md")),
        sort_key,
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
            },
            pdfs,
            notes,
            expressed: 22,
            layout: SavedLayout {
                workspace,
                split: crate::theme::metrics::SPLIT_PDF_NOTE,
                folded: [false; 2],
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
        },
        removed_pdfs: Vec::new(),
    }
}

/// 23/12/2026 22:40 UTC.
const YESTERDAY_2240_MS: i64 = NOW_MS - 10 * HOUR_MS - 20 * 60_000;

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
            title: title.to_owned().into(),
            path: PathBuf::from(format!("D:/Tài liệu/{title}.pdf")),
            sort_key,
            page_count: Some(pages),
            read: vec![0..read],
            last_page: PageIx::from_display(read),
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
            },
            pdfs,
            notes: Vec::new(),
            expressed: 0,
            layout: SavedLayout::default(),
            last_session: None,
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
        let ocr = state
            .projects
            .iter()
            .flat_map(|p| &p.data.pdfs)
            .find_map(|d| match d.status {
                DocStatus::Ocr { done, total } => Some(done as f32 / total as f32),
                _ => None,
            });
        Task::ready(Ok(Startup {
            projects: state.summaries(),
            current: state.projects.first().map(Project::data),
            settings: state.settings.clone(),
            jobs: JobStatus {
                label: if ocr.is_some() {
                    crate::strings::JOB_OCR.into()
                } else {
                    crate::strings::JOB_IDLE.into()
                },
                detail: None,
                progress: ocr,
            },
            notice: None,
        }))
    }

    fn events(&self) -> Option<flume::Receiver<AppEvent>> {
        self.events.borrow_mut().take()
    }

    fn open_project(&self, id: ProjectId, cx: &App) -> Task<Result<ProjectData>> {
        let project = self.state.borrow_mut().project(id).map(|p| p.data());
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
            project.data.summary.folder = new.folder;
            for path in new.pdfs.iter().filter(|p| is_pdf(p)) {
                let after = project.data.pdfs.last().map(|p| p.sort_key.clone());
                let item = state.pdf_from_path(path, after.as_deref());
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
                let after = pdfs.iter().map(|d| d.sort_key.clone()).max();
                let item = s.pdf_from_path(&path, after.as_deref());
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

    fn mark_read(&self, id: DocId, _: &App) -> Task<Result<PdfItem>> {
        self.write("mark_read", |s| {
            let item = s.doc(id)?;
            item.read = vec![0..item.page_count.unwrap_or(0)];
            Ok(item.clone())
        })
    }

    fn mark_finished(&self, id: DocId, finished: bool, _: &App) -> Task<Result<()>> {
        self.write("mark_finished", |s| {
            s.doc(id)?.finished = finished;
            Ok(())
        })
    }

    fn create_note(&self, project: ProjectId, title: String, _: &App) -> Task<Result<NoteItem>> {
        self.write("create_note", |s| {
            let id = NoteId(s.fresh_id());
            let p = s.project(project)?;
            let after = p.data.notes.iter().map(|n| n.sort_key.as_str()).max();
            let item = NoteItem {
                id,
                path: p.data.summary.folder.join(format!("{title}.md")),
                title: title.into(),
                sort_key: sort_key_between(after, None),
                modified_ms: NOW_MS,
            };
            p.data.notes.push(item.clone());
            Ok(item)
        })
    }

    fn companion_note(&self, project: ProjectId, doc: DocId, cx: &App) -> Task<Result<NoteItem>> {
        let title = {
            let mut state = self.state.borrow_mut();
            match state.doc(doc) {
                Ok(d) => crate::strings::companion_title(&d.title),
                Err(e) => return Task::ready(Err(e)),
            }
        };
        let existing = self
            .project(project)
            .and_then(|p| p.notes.into_iter().find(|n| n.title.as_ref() == title));
        match existing {
            Some(note) => Task::ready(Ok(note)),
            None => self.create_note(project, title, cx),
        }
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
        _: &App,
    ) -> Task<Result<()>> {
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

    fn set_sort_key(
        &self,
        project: ProjectId,
        item: ItemId,
        key: String,
        _: &App,
    ) -> Task<Result<()>> {
        self.write("set_sort_key", |s| {
            let data = &mut s.project(project)?.data;
            match item {
                ItemId::Pdf(id) => {
                    if let Some(d) = data.pdfs.iter_mut().find(|d| d.id == id) {
                        d.sort_key = key;
                    }
                }
                ItemId::Note(id) => {
                    if let Some(n) = data.notes.iter_mut().find(|n| n.id == id) {
                        n.sort_key = key;
                    }
                }
            }
            Ok(())
        })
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
