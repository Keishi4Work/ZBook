use crate::service::*;
use gpui::{EventEmitter, SharedString};
use std::rc::Rc;
use zbook_core::workspace::TabKind;
use zbook_core::{DocId, NoteId, PageIx, ProjectId};

/// Hai loại file trong sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Pdf,
    Note,
}

impl Group {
    pub const ALL: [Self; 2] = [Self::Pdf, Self::Note];

    pub fn of(item: ItemId) -> Self {
        if item.is_pdf() { Self::Pdf } else { Self::Note }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Danh sách project, PDF và ghi chú đang có trong bộ nhớ.
pub struct Library {
    pub projects: Vec<ProjectSummary>,
    pub current: Option<ProjectData>,
    pub jobs: Jobs,
    /// [`Jobs::failures`] lúc người dùng xem bảng Việc nền gần nhất.
    seen_failures: u32,
    /// Trang ở project khác, chờ project đó mở xong.
    pub landing: Option<(ProjectId, DocId, PageIx)>,
    /// Hàng vừa được báo là trùng.
    pub flagged: Option<ItemId>,
    /// Tăng mỗi khi đoạn vướng hoặc đoạn đã diễn đạt đổi, để tab Tiến độ nạp lại.
    pub passages_version: u64,
    /// Tăng mỗi khi nội dung ghi chú trong kho có thể đã đổi, để PDF xếp lại dấu của các đoạn đã trích.
    pub notes_version: u64,
    /// [`Arrangement::rev`] của lần sắp xếp gần nhất: hàng PDF đọc từ trước đó còn mang chỗ cũ.
    pub(super) arranged: u64,
    /// Sự kiện tới trước khi hàng của nó có mặt.
    early: Vec<Early>,
    /// Danh sách ghi chú tới trước khi project của nó hiện ra.
    early_notes: Option<(ProjectId, Vec<NoteItem>, Vec<FolderItem>, u64)>,
    pub service: Rc<dyn LibraryService>,
}

/// Mật khẩu vừa gõ mở được file này: nơi khác đang hỏi thì mở luôn.
pub struct Unlocked(pub DocId);

impl EventEmitter<Unlocked> for Library {}

/// Người dùng vừa xóa dữ liệu của một PDF: phần đang hiện phải biến mất theo.
#[derive(Clone, Copy, Debug)]
pub struct Cleared {
    pub doc: DocId,
    pub marks: bool,
    pub ai: bool,
}

impl EventEmitter<Cleared> for Library {}

struct Early {
    project: ProjectId,
    item: PdfItem,
    /// Đây là PDF mới thêm, không phải trạng thái mới của hàng đã có.
    added: bool,
}

impl Library {
    pub fn new(service: Rc<dyn LibraryService>) -> Self {
        Self {
            passages_version: 0,
            notes_version: 0,
            projects: Vec::new(),
            current: None,
            jobs: Jobs::default(),
            seen_failures: 0,
            landing: None,
            flagged: None,
            arranged: 0,
            early: Vec::new(),
            early_notes: None,
            service,
        }
    }

    /// Số trang lỗi cần báo ở chân sidebar: có trang vừa lỗi mà người dùng chưa mở bảng Việc nền.
    pub fn new_failures(&self) -> Option<u32> {
        let failed = self.jobs.docs.iter().map(|d| d.failed).sum();
        (self.jobs.failures > self.seen_failures && failed > 0).then_some(failed)
    }

    /// `true` khi có trang lỗi chưa xem.
    pub fn see_failures(&mut self) -> bool {
        std::mem::replace(&mut self.seen_failures, self.jobs.failures) != self.jobs.failures
    }

    pub fn job(&self, id: DocId) -> Option<&DocJob> {
        self.jobs.docs.iter().find(|d| d.id == id)
    }

    /// Một lần diễn đạt vừa được lưu; `expressed` là số đoạn đã diễn đạt của project.
    pub fn said(&mut self, project: ProjectId, expressed: u32) {
        self.passages_version += 1;
        let same = |p: &&mut ProjectData| p.summary.id == project;
        if let Some(data) = self.current.as_mut().filter(same) {
            data.expressed = expressed;
        }
    }

    /// Đổi project đang mở.
    pub fn show(&mut self, project: Option<ProjectData>) {
        self.current = project;
        self.arranged = 0;
        self.flagged = None;
        let current = self.project_id();
        for early in std::mem::take(&mut self.early) {
            if current == Some(early.project)
                && !self.replace_pdf(early.item.clone())
                && early.added
            {
                self.add_pdf(early.item);
            }
        }
        if let Some((project, items, folders, rev)) = self.early_notes.take() {
            self.set_notes(project, items, folders, rev);
        }
        self.sync_summary();
    }

    /// Nạp lại project đang mở. Sự kiện tới trong lúc chờ có thể mới hơn bản vừa đọc, nên giữ những hàng đó.
    pub fn refresh(&mut self, project: ProjectData) {
        let same = |old: &mut ProjectData| old.summary.id == project.summary.id;
        let Some(old) = self.current.take_if(same) else {
            return;
        };
        let rev = project.rev;
        let stale = rev < self.arranged;
        self.current = Some(project);
        // Bản vừa đọc có trước lần sắp xếp gần nhất: PDF ở yên chỗ đang thấy
        for old in old.pdfs.iter().filter(|_| stale) {
            let pdfs = self.current.iter_mut().flat_map(|p| &mut p.pdfs);
            if let Some(new) = pdfs.into_iter().find(|d| d.id == old.id) {
                (new.folder, new.sort_key) = (old.folder, old.sort_key.clone());
            }
        }
        for item in old.pdfs.into_iter().filter(|p| p.rev > rev) {
            self.add_pdf(item);
        }
        self.set_notes(old.summary.id, old.notes, old.folders, old.rev);
        self.sort_rows();
    }

    /// Thay cả danh sách ghi chú và thư mục. `false` khi danh sách này không mới hơn.
    pub(super) fn set_notes(
        &mut self,
        project: ProjectId,
        items: Vec<NoteItem>,
        folders: Vec<FolderItem>,
        rev: u64,
    ) -> bool {
        let Some(p) = self
            .current
            .as_mut()
            .filter(|p| p.summary.id == project && p.rev < rev)
        else {
            return false;
        };
        p.rev = rev;
        p.notes = items;
        p.folders = folders;
        self.notes_version += 1;
        true
    }

    /// Thêm hàng vào project đang mở, đúng chỗ theo `sort_key`. `false` khi đã có hàng đó.
    pub fn add_pdf(&mut self, item: PdfItem) -> bool {
        if self.pdf(item.id).is_some() {
            return self.replace_pdf(item);
        }
        let (id, project) = (item.id, self.project_id());
        self.put_pdf(item);
        let mine = |e: &Early| Some(e.project) == project && e.item.id == id;
        if let Some(at) = self.early.iter().position(mine) {
            let early = self.early.swap_remove(at);
            self.replace_pdf(early.item);
        }
        true
    }

    fn keep_early(&mut self, new: Early) {
        let same = |e: &&mut Early| e.project == new.project && e.item.id == new.item.id;
        match self.early.iter_mut().find(same) {
            Some(old) => {
                old.added |= new.added;
                if new.item.rev >= old.item.rev {
                    old.item = new.item;
                }
            }
            None => self.early.push(new),
        }
    }

    /// Các project theo lần mở gần nhất, project đang mở đứng đầu.
    pub fn recent(&self) -> Vec<&ProjectSummary> {
        let current = self.project_id();
        let mut all: Vec<_> = self.projects.iter().collect();
        all.sort_by_key(|p| std::cmp::Reverse((Some(p.id) == current, p.opened_ms)));
        all
    }

    pub fn project_id(&self) -> Option<ProjectId> {
        self.current.as_ref().map(|p| p.summary.id)
    }

    pub fn pdf(&self, id: DocId) -> Option<&PdfItem> {
        self.current.as_ref()?.pdfs.iter().find(|p| p.id == id)
    }

    /// Các PDF mà liên kết trong ghi chú tới được, xem [`PdfItem::link`]. `None`: chưa đọc xong project.
    pub fn links(&self) -> Option<Vec<[u8; 8]>> {
        let pdfs = &self.current.as_ref()?.pdfs;
        let all = pdfs
            .iter()
            .flat_map(|p| std::iter::once(p.link).chain(p.old_links.iter().copied()));
        Some(all.collect())
    }

    pub fn note(&self, id: NoteId) -> Option<&NoteItem> {
        self.current.as_ref()?.notes.iter().find(|n| n.id == id)
    }

    pub fn has(&self, item: ItemId) -> bool {
        self.title(item).is_some()
    }

    pub fn title(&self, item: ItemId) -> Option<SharedString> {
        match item {
            ItemId::Pdf(id) => self.pdf(id).map(|p| p.title.clone()),
            ItemId::Note(id) => self.note(id).map(|n| n.title.clone()),
        }
    }

    pub fn tab_title(&self, kind: TabKind) -> SharedString {
        ItemId::from_tab(kind)
            .map_or(Some(crate::strings::PROGRESS_TAB.into()), |i| self.title(i))
            .unwrap_or_default()
    }

    /// Mọi file cùng loại theo thứ tự trong sidebar: trong các thư mục trước, rồi tới file chưa xếp.
    pub fn items(&self, group: Group) -> Vec<ItemId> {
        let all: Vec<_> = self.folders().iter().map(|f| f.id).collect();
        (self.tree(&all).into_iter())
            .filter_map(|row| row.entry.item())
            .filter(|item| Group::of(*item) == group)
            .chain(self.loose(group))
            .collect()
    }

    /// File chưa xếp vào thư mục nào.
    pub fn loose(&self, group: Group) -> Vec<ItemId> {
        let Some(p) = &self.current else {
            return Vec::new();
        };
        match group {
            Group::Pdf => (p.pdfs.iter())
                .filter(|d| d.folder.is_none())
                .map(|d| ItemId::Pdf(d.id))
                .collect(),
            Group::Note => (p.notes.iter())
                .filter(|n| n.folder.is_none())
                .map(|n| ItemId::Note(n.id))
                .collect(),
        }
    }

    /// Trang đã đọc và tổng số trang của project.
    pub fn totals(&self) -> (u32, u32) {
        let Some(p) = &self.current else {
            return (0, 0);
        };
        p.pdfs.iter().fold((0, 0), |(r, t), d| {
            (r + d.read_pages(), t + d.counted_pages().unwrap_or(0))
        })
    }

    /// Số PDF đang ở cùng trạng thái, ví dụ cùng nằm trên ổ `E:` chưa cắm.
    pub fn same_status(&self, status: &DocStatus) -> usize {
        let pdfs = self.current.iter().flat_map(|p| &p.pdfs);
        pdfs.filter(|p| p.status == *status).count()
    }

    pub fn is_empty_project(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|p| p.pdfs.is_empty() && p.notes.is_empty() && p.folders.is_empty())
    }

    /// Vị trí trong danh sách file chưa xếp.
    pub fn index_of(&self, item: ItemId) -> Option<usize> {
        self.loose(Group::of(item)).iter().position(|i| *i == item)
    }

    pub fn set_title(&mut self, item: ItemId, name: &str) {
        let Some(p) = &mut self.current else { return };
        let name: SharedString = name.to_owned().into();
        match item {
            ItemId::Pdf(id) => {
                if let Some(d) = p.pdfs.iter_mut().find(|d| d.id == id) {
                    d.title = name;
                }
            }
            ItemId::Note(id) => {
                if let Some(n) = p.notes.iter_mut().find(|n| n.id == id) {
                    n.title = name;
                }
            }
        }
    }

    pub fn rename_project(&mut self, id: ProjectId, name: &str) {
        let current = self.current.as_mut().map(|p| &mut p.summary);
        for summary in self.projects.iter_mut().chain(current) {
            if summary.id == id {
                summary.name = name.to_owned().into();
            }
        }
    }

    /// Thay một hàng đã có bằng bản mới từ dịch vụ. `false` khi không có hàng đó hoặc không có gì mới.
    pub fn replace_pdf(&mut self, mut item: PdfItem) -> bool {
        let arranged = self.arranged;
        let Some(old) = self
            .current
            .as_mut()
            .and_then(|p| p.pdfs.iter_mut().find(|d| d.id == item.id))
        else {
            return false;
        };
        if item.rev < old.rev {
            return false;
        }
        if item.rev < arranged {
            (item.folder, item.sort_key) = (old.folder, old.sort_key.clone());
        }
        let changed = *old != item;
        *old = item;
        self.sync_summary();
        changed
    }

    pub fn take_pdf(&mut self, id: DocId) -> Option<PdfItem> {
        let pdfs = &mut self.current.as_mut()?.pdfs;
        let index = pdfs.iter().position(|d| d.id == id)?;
        Some(pdfs.remove(index))
    }

    /// Hàng `old` nhận nội dung mới. Mang số khác thì `old` đã nhập vào PDF đó.
    pub fn swap_pdf(&mut self, old: DocId, item: PdfItem) {
        if item.id != old {
            self.take_pdf(old);
        }
        if self.pdf(item.id).is_some() {
            self.replace_pdf(item);
        } else {
            self.put_pdf(item);
            self.sync_summary();
        }
    }

    /// Xếp theo `sort_key`, nên hàng vừa gỡ được trả về đúng chỗ cũ kể cả khi vừa có file mới.
    fn put_pdf(&mut self, item: PdfItem) {
        if let Some(p) = &mut self.current {
            let at = p.pdfs.partition_point(|d| d.sort_key < item.sort_key);
            p.pdfs.insert(at, item);
        }
    }

    pub fn take_note(&mut self, id: NoteId) -> Option<(usize, NoteItem)> {
        let notes = &mut self.current.as_mut()?.notes;
        let index = notes.iter().position(|n| n.id == id)?;
        Some((index, notes.remove(index)))
    }

    /// Cập nhật danh sách project trong menu từ project đang mở.
    pub fn sync_summary(&mut self) {
        let (read, total) = self.totals();
        let Some(p) = &mut self.current else { return };
        p.summary.pdf_count = p.pdfs.len();
        p.summary.note_count = p.notes.len();
        p.summary.read_pages = read;
        p.summary.total_pages = total;
        p.summary.books = p.pdfs.iter().take(SHELF_BOOKS).map(Book::from).collect();
        if let Some(s) = self.projects.iter_mut().find(|s| s.id == p.summary.id) {
            *s = p.summary.clone();
        }
    }

    /// Áp một sự kiện nền. `false` khi không có gì đổi.
    pub fn apply(&mut self, event: AppEvent) -> bool {
        let current = self.project_id();
        match event {
            AppEvent::Pdf { project, item } => {
                if current == Some(project) && self.pdf(item.id).is_some() {
                    return self.replace_pdf(item);
                }
                // Hàng chưa tới, hoặc vừa bị gỡ: `added` là `false` nên nó không sống lại
                self.keep_early(Early {
                    project,
                    item,
                    added: false,
                });
                return false;
            }
            AppEvent::PdfAdded { project, item } => {
                if current != Some(project) {
                    self.keep_early(Early {
                        project,
                        item,
                        added: true,
                    });
                    return false;
                }
                let added = self.add_pdf(item);
                self.sync_summary();
                return added;
            }
            AppEvent::Note { project, item } => {
                let Some(p) = self.current.as_mut().filter(|_| current == Some(project)) else {
                    return false;
                };
                // Kể cả ghi chú vừa tạo, hàng của nó sắp được thêm: đoạn trích đầu tiên nằm trong đó
                self.notes_version += 1;
                match p.notes.iter_mut().find(|n| n.id == item.id) {
                    Some(old) => *old = item,
                    None => return false,
                }
            }
            AppEvent::Notes {
                project,
                items,
                folders,
                rev,
            } => {
                if current != Some(project) {
                    self.early_notes = Some((project, items, folders, rev));
                    return false;
                }
                if !self.set_notes(project, items, folders, rev) {
                    return false;
                }
                self.sync_summary();
            }
            // Khung báo thẳng bằng toast.
            AppEvent::Failed(_) => return false,
            AppEvent::Projects(projects) => self.projects = projects,
            AppEvent::Jobs(jobs) => {
                if self.jobs == jobs {
                    return false;
                }
                self.jobs = jobs;
            }
        }
        true
    }
}
