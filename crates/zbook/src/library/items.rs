//! Dựng các dòng của giao diện từ kho. Chỉ SQL: việc file còn trên đĩa hay không ở [`super::files`].

use gpui::SharedString;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use zbook_core::{DocId, FolderId, PageIx, ProjectId};
use zbook_ingest::{DIED, OcrError, SILENT};
use zbook_pdf::OutlineItem;
use zbook_store::doc::{DocState, ProjectDoc};
use zbook_store::page::{PageCounts, TextStatus};
use zbook_store::progress::PageRead;
use zbook_store::project::Project;
use zbook_store::{
    Connection, Error, Result, doc, folder, note, note_key, page, passage, progress,
    project as projects,
};
use zbook_ui::service::*;
use zbook_ui::strings;

/// Cột `doc_view.fit`: vừa bề rộng, hoặc theo đúng mức zoom.
pub const FIT_WIDTH: &str = "width";
pub const FIT_NONE: &str = "none";

/// Gọi trước câu đọc đầu tiên: lệnh ghi nào xong sau đó sẽ báo lại bằng số lớn hơn.
pub fn next_rev() -> u64 {
    static REV: AtomicU64 = AtomicU64::new(1);
    REV.fetch_add(1, Ordering::Relaxed)
}

pub fn summary(c: &Connection, p: Project) -> Result<ProjectSummary> {
    let progress = progress::of_project(c, p.id)?;
    let total: progress::Progress = progress.iter().map(|(_, p)| *p).sum();
    Ok(ProjectSummary {
        id: p.id,
        name: p.name.into(),
        folder: p.folder,
        folder_missing: false,
        pdf_count: progress.len(),
        note_count: note::list(c, p.id)?.len(),
        read_pages: total.read,
        total_pages: total.total,
        opened_ms: p.opened_at,
        books: doc::list(c, p.id)?
            .into_iter()
            .take(SHELF_BOOKS)
            .map(|d| Book {
                id: d.doc.id,
                link: d.doc.hash.prefix(),
                title: d.doc.title.into(),
                ready: d.doc.state == DocState::Ok && d.doc.page_count.is_some(),
            })
            .collect(),
    })
}

pub fn project(c: &Connection, id: ProjectId) -> Result<ProjectData> {
    let rev = next_rev();
    let p = projects::get(c, id)?.ok_or(Error::NotFound("project"))?;
    let folder = p.folder.clone();
    let folders = folder::list(c, id)?;
    let tree = Tree::new(&folders);
    let counts = page::counts_in_project(c, id)?;
    let counts_of = |id| {
        counts
            .iter()
            .find(|(d, _)| *d == id)
            .map_or_else(PageCounts::default, |(_, c)| *c)
    };
    let pdfs = doc::list(c, id)?
        .into_iter()
        .map(|d| {
            let counts = counts_of(d.doc.id);
            row(c, d, counts, rev)
        })
        .collect::<Result<_>>()?;
    let notes = note::list(c, id)?
        .into_iter()
        .map(|n| note_item(&folder, &tree, n))
        .collect();
    let folders = tree.items(&folder, folders);
    // Bố cục của bản app khác mà không đọc được thì về mặc định, không cản việc mở project.
    let homes = folder::homes(c, id)?;
    let homes = [homes.pdf, homes.note];
    let layout = match projects::layout(c, id)? {
        Some(json) => serde_json::from_str(&json).unwrap_or_default(),
        // Project mới: mở sẵn hai thư mục, để thấy ngay file vừa thêm
        None => SavedLayout {
            open_folders: homes.into_iter().flatten().collect(),
            ..SavedLayout::default()
        },
    };
    Ok(ProjectData {
        rev,
        summary: summary(c, p)?,
        pdfs,
        notes,
        folders,
        expressed: passage::expressed(c, id)?,
        layout,
        last_session: last_session(c, id)?,
        homes,
        notice: None,
    })
}

/// `rev` lấy từ [`next_rev`] trước câu đọc đầu tiên của cả lượt.
pub fn pdf(c: &Connection, project: ProjectId, id: DocId, rev: u64) -> Result<Option<PdfItem>> {
    let Some(d) = doc::list(c, project)?.into_iter().find(|d| d.doc.id == id) else {
        return Ok(None);
    };
    let counts = page::counts(c, id)?;
    row(c, d, counts, rev).map(Some)
}

fn row(c: &Connection, d: ProjectDoc, counts: PageCounts, rev: u64) -> Result<PdfItem> {
    let id = d.doc.id;
    // File thay bằng bản ngắn hơn thì ghi nhận của các trang thừa còn trong kho
    let end = d.doc.page_count.unwrap_or(u32::MAX);
    let mut pages = progress::pages(c, id)?;
    pages.retain(|p| p.page.0 < end);
    let last = progress::view(c, id)?;
    let old_links = doc::old_hashes(c, id)?.iter().map(|h| h.prefix()).collect();
    let having =
        |of: fn(&PageRead) -> bool| ranges(pages.iter().filter(|p| of(p)).map(|p| p.page.0));
    Ok(PdfItem {
        id,
        link: d.doc.hash.prefix(),
        old_links,
        title: d.doc.title.into(),
        path: d.path.unwrap_or_default(),
        sort_key: d.sort_key,
        folder: d.folder,
        page_count: d.doc.page_count,
        read: having(|p| p.read),
        skipped: having(|p| p.skipped),
        last_page: (last.as_ref()).map(|v| PageIx(v.page.0.min(end.saturating_sub(1)))),
        last_zoom: last
            .as_ref()
            .and_then(|v| (v.fit != FIT_WIDTH).then_some(v.zoom as f32)),
        last_top: last.map_or(0.0, |v| v.y_frac as f32),
        status: match d.doc.state {
            DocState::Checking => DocStatus::Checking,
            DocState::Locked => DocStatus::Locked,
            DocState::Broken => DocStatus::Broken(d.doc.broken_reason.unwrap_or_default().into()),
            DocState::Ok => match counts.status() {
                TextStatus::Checking => DocStatus::Checking,
                TextStatus::Ocr { done: 0, .. } => DocStatus::Queued,
                TextStatus::Ocr { done, total } => DocStatus::Ocr { done, total },
                TextStatus::Ready | TextStatus::ReadyWithErrors(_) => DocStatus::Ready,
            },
        },
        finished: d.doc.finished_at.is_some(),
        rev,
    })
}

/// Lý do một trang lỗi, viết cho người đọc. Câu gốc đã nằm trong nhật ký.
pub fn page_reason(why: &str) -> &'static str {
    if why == SILENT || why == OcrError::TimedOut.to_string() {
        strings::PAGE_TOO_SLOW
    } else if why == DIED {
        strings::PAGE_CRASHED
    } else {
        strings::PAGE_UNREADABLE
    }
}

/// Gộp các trang tăng dần thành khoảng.
fn ranges(pages: impl Iterator<Item = u32>) -> Vec<Range<u32>> {
    let mut out: Vec<Range<u32>> = Vec::new();
    for p in pages {
        match out.last_mut() {
            Some(r) if r.end == p => r.end += 1,
            _ => out.push(p..p + 1),
        }
    }
    out
}

/// Tra thư mục chứa một đường dẫn trong project.
pub struct Tree(HashMap<String, FolderId>);

impl Tree {
    pub fn new(folders: &[folder::Folder]) -> Self {
        let key = |f: &folder::Folder| (note_key(&f.rel_path), f.id);
        Self(folders.iter().map(key).collect())
    }

    fn above(&self, rel_path: &str) -> Option<FolderId> {
        let dir = folder::parent(rel_path)?;
        self.0.get(&note_key(dir)).copied()
    }

    /// `dir` là thư mục project.
    pub fn items(&self, dir: &Path, folders: Vec<folder::Folder>) -> Vec<FolderItem> {
        let item = |f: folder::Folder| FolderItem {
            id: f.id,
            parent: self.above(&f.rel_path),
            name: f.name().to_owned().into(),
            path: dir.join(&f.rel_path),
            sort_key: f.sort_key,
        };
        folders.into_iter().map(item).collect()
    }
}

pub fn note_item(dir: &Path, tree: &Tree, n: note::Note) -> NoteItem {
    NoteItem {
        folder: tree.above(&n.rel_path),
        id: n.id,
        title: n.title.into(),
        path: dir.join(PathBuf::from(n.rel_path)),
        sort_key: n.sort_key,
        modified_ms: 0,
    }
}

fn last_session(c: &Connection, project: ProjectId) -> Result<Option<LastSession>> {
    let Some((doc, view)) = progress::resume(c, project)? else {
        return Ok(None);
    };
    let Some(at_ms) = progress::viewed_at(c, doc)? else {
        return Ok(None);
    };
    let outline = page::outline(c, doc)?;
    Ok(Some(LastSession {
        at_ms,
        heading: outline.and_then(|json| heading(&json, view.page)),
    }))
}

/// Mục gần nhất bắt đầu trước hoặc ngay tại trang này. Mục lục có thể không xếp theo trang.
fn heading(outline_json: &str, page: PageIx) -> Option<SharedString> {
    let items: Vec<OutlineItem> = serde_json::from_str(outline_json).ok()?;
    items
        .into_iter()
        .filter(|i| i.page.is_some_and(|p| p <= page))
        .max_by_key(|i| i.page)
        .map(|i| i.title.into())
}

#[cfg(test)]
mod tests {
    use super::{OutlineItem, PageIx, heading, ranges};

    #[test]
    fn pages_become_ranges() {
        assert_eq!(ranges([0, 1, 2, 5, 7, 8].into_iter()), [0..3, 5..6, 7..9]);
        assert!(ranges(std::iter::empty()).is_empty());
    }

    #[test]
    fn the_last_heading_ignores_the_order_of_the_outline() {
        let items =
            [("Một", 1), ("Hai", 40), ("Mục lục hình", 2)].map(|(title, page)| OutlineItem {
                title: title.into(),
                level: 0,
                page: Some(PageIx(page)),
                y: None,
            });
        let json = serde_json::to_string(&items).unwrap();
        let at = |page| heading(&json, PageIx(page)).map(String::from);
        assert_eq!(at(47).as_deref(), Some("Hai"));
        assert_eq!((at(5).as_deref(), at(0)), (Some("Mục lục hình"), None));
    }
}
