//! Cây thư mục trong sidebar: các dòng đang thấy, chỗ của từng dòng, và việc dời chúng.

use super::library::Library;
use crate::service::*;
use gpui::SharedString;
use zbook_core::FolderId;
use zbook_core::workspace::sort_key_between;

/// Một dòng đang hiện trong sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub entry: Entry,
    /// 0 là dòng ngoài cùng.
    pub depth: usize,
    pub parent: Option<FolderId>,
    /// Thư mục đang mở ra.
    pub open: bool,
}

/// Chỗ thả một nhóm dòng.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Cuối thư mục này; `None` là ra khỏi mọi thư mục.
    Into(Option<FolderId>),
    /// Sát dòng này, trong cùng thư mục với nó.
    Beside { row: Entry, after: bool },
}

impl Library {
    pub fn folders(&self) -> &[FolderItem] {
        self.current.as_ref().map_or(&[], |p| &p.folders)
    }

    pub fn folder(&self, id: FolderId) -> Option<&FolderItem> {
        self.folders().iter().find(|f| f.id == id)
    }

    /// Thư mục trực tiếp chứa dòng này.
    pub fn parent_of(&self, entry: Entry) -> Option<FolderId> {
        match entry {
            Entry::Folder(id) => self.folder(id)?.parent,
            Entry::Item(ItemId::Pdf(id)) => self.pdf(id)?.folder,
            Entry::Item(ItemId::Note(id)) => self.note(id)?.folder,
        }
    }

    pub fn entry_title(&self, entry: Entry) -> Option<SharedString> {
        match entry {
            Entry::Folder(id) => self.folder(id).map(|f| f.name.clone()),
            Entry::Item(item) => self.title(item),
        }
    }

    /// Các thư mục chứa `folder`, tính cả nó, từ trong ra ngoài.
    pub fn chain(&self, folder: Option<FolderId>) -> Vec<FolderId> {
        let mut out = Vec::new();
        let mut at = folder;
        while let Some(id) = at.filter(|id| !out.contains(id)) {
            out.push(id);
            at = self.folder(id).and_then(|f| f.parent);
        }
        out
    }

    /// Đường dẫn để đọc: `Toán / Chương 1`.
    pub fn folder_path(&self, folder: FolderId) -> String {
        let names = self.chain(Some(folder)).into_iter().rev();
        let names: Vec<_> = names
            .filter_map(|id| Some(self.folder(id)?.name.to_string()))
            .collect();
        names.join(" / ")
    }

    /// Mọi thứ trong project với chỗ và khóa thứ tự của nó.
    fn entries(&self) -> impl Iterator<Item = (Entry, Option<FolderId>, &str)> {
        let p = self.current.iter();
        let folders = p.clone().flat_map(|p| &p.folders);
        let pdfs = p.clone().flat_map(|p| &p.pdfs);
        let notes = p.flat_map(|p| &p.notes);
        (folders.map(|f| (Entry::Folder(f.id), f.parent, f.sort_key.as_str())))
            .chain(pdfs.map(|d| (ItemId::Pdf(d.id).into(), d.folder, d.sort_key.as_str())))
            .chain(notes.map(|n| (ItemId::Note(n.id).into(), n.folder, n.sort_key.as_str())))
    }

    /// Mọi thứ nằm trực tiếp trong thư mục, theo thứ tự người dùng xếp. Hai dòng trùng khóa thì thư mục, PDF rồi ghi chú.
    pub fn children(&self, folder: Option<FolderId>) -> Vec<Entry> {
        let mut here: Vec<_> = self.entries().filter(|(_, at, _)| *at == folder).collect();
        here.sort_by_key(|(_, _, key)| *key);
        here.into_iter().map(|(entry, ..)| entry).collect()
    }

    /// Các dòng cùng thư mục với dòng này, tính cả nó.
    pub fn siblings(&self, entry: Entry) -> Vec<Entry> {
        self.children(self.parent_of(entry))
    }

    /// Số file bên trong, ở mọi cấp. `only`: chỉ đếm loại này.
    pub fn count_in(&self, folder: FolderId, only: Option<Group>) -> usize {
        let counts = |entry: Entry| {
            (entry.item()).is_some_and(|item| only.is_none_or(|group| Group::of(item) == group))
        };
        self.entries()
            .filter(|(entry, at, _)| counts(*entry) && self.chain(*at).contains(&folder))
            .count()
    }

    /// Các dòng của cây khi những thư mục này đang mở. Đang lọc thì bỏ file loại kia và những thư mục chỉ chứa chúng;
    /// thư mục trống vẫn hiện, để còn xếp file vào.
    pub fn tree(&self, open: &[FolderId], only: Option<Group>) -> Vec<Row> {
        let mut out = Vec::new();
        self.walk(None, 0, &|id| open.contains(&id), only, &mut out);
        out
    }

    /// Như khi mọi thư mục đều mở.
    pub fn whole_tree(&self, only: Option<Group>) -> Vec<Row> {
        let mut out = Vec::new();
        self.walk(None, 0, &|_| true, only, &mut out);
        out
    }

    fn walk(
        &self,
        parent: Option<FolderId>,
        depth: usize,
        is_open: &dyn Fn(FolderId) -> bool,
        only: Option<Group>,
        out: &mut Vec<Row>,
    ) {
        for entry in self.children(parent) {
            let hidden = only.is_some_and(|group| match entry {
                Entry::Item(item) => Group::of(item) != group,
                Entry::Folder(id) => {
                    self.count_in(id, None) > 0 && self.count_in(id, Some(group)) == 0
                }
            });
            if hidden {
                continue;
            }
            let folder = entry.folder();
            let open = folder.is_some_and(is_open);
            out.push(Row {
                entry,
                depth,
                parent,
                open,
            });
            if open {
                self.walk(folder, depth + 1, is_open, only, out);
            }
        }
    }

    /// Bỏ những dòng nằm trong một thư mục cũng đang được chọn: chúng đi theo thư mục đó.
    pub fn outermost(&self, entries: &[Entry]) -> Vec<Entry> {
        let mut out: Vec<Entry> = Vec::new();
        for entry in entries {
            let above = self.chain(self.parent_of(*entry));
            let carried = above.iter().any(|f| entries.contains(&Entry::Folder(*f)));
            if !carried && !out.contains(entry) {
                out.push(*entry);
            }
        }
        out
    }

    fn key_of(&self, entry: Entry) -> Option<&str> {
        Some(match entry {
            Entry::Folder(id) => &self.folder(id)?.sort_key,
            Entry::Item(ItemId::Pdf(id)) => &self.pdf(id)?.sort_key,
            Entry::Item(ItemId::Note(id)) => &self.note(id)?.sort_key,
        })
    }

    /// Có dời được thư mục này vào chỗ đó không: không vào chính nó hay thư mục con của nó.
    pub fn fits(&self, entry: Entry, to: Option<FolderId>) -> bool {
        entry
            .folder()
            .is_none_or(|id| !self.chain(to).contains(&id))
    }

    /// Tính chỗ mới cho một nhóm dòng, giữ thứ tự đang thấy giữa chúng. Dòng không vào được đó thì bỏ ra; rỗng khi
    /// không có gì đổi.
    pub fn plan(&self, entries: &[Entry], spot: Spot) -> Vec<Move> {
        let (to, beside) = match spot {
            Spot::Into(to) => (to, None),
            Spot::Beside { row, after } => (self.parent_of(row), Some((row, after))),
        };
        let mut going = self.outermost(entries);
        going.retain(|e| {
            let stays = beside.is_none() && self.parent_of(*e) == to;
            !stays && self.fits(*e, to) && self.entry_title(*e).is_some()
        });
        if going.len() > 1 {
            let order: Vec<_> = (self.whole_tree(None).iter()).map(|r| r.entry).collect();
            going.sort_by_key(|e| order.iter().position(|o| o == e));
        }
        if going.is_empty() {
            return Vec::new();
        }
        let now = self.children(to);
        let stays = |e: &Entry| !going.contains(e);
        let rest: Vec<Entry> = now.iter().copied().filter(stays).collect();
        let at = match beside
            .and_then(|(row, after)| Some((now.iter().position(|e| *e == row)?, after)))
        {
            Some((row, after)) => (now[..row + usize::from(after)].iter())
                .filter(|e| stays(e))
                .count(),
            None => rest.len(),
        };
        let mut new = rest.clone();
        new.splice(at..at, going.iter().copied());
        // Thả lại đúng chỗ cũ
        if new == now {
            return Vec::new();
        }
        let place = |entry: Entry, last: &mut Option<String>, next: Option<&str>| {
            let key = sort_key_between(last.as_deref(), next);
            *last = Some(key.clone());
            Move { entry, to, key }
        };
        let key = |at: usize| rest.get(at).and_then(|e| self.key_of(*e));
        let (before, after) = (at.checked_sub(1).and_then(key), key(at));
        // Khóa nằm sát dòng làm mốc trong cả project, không chỉ trong thư mục: hai dòng khác thư mục không bao giờ trùng
        // khóa, nên sau này gom chung vẫn còn thứ tự.
        let keys = || {
            self.entries()
                .filter(|(e, ..)| stays(e))
                .map(|(.., key)| key)
        };
        let end = || keys().max().map(str::to_owned);
        if before
            .zip(after)
            .is_some_and(|(before, after)| before >= after)
        {
            // Hai hàng trùng khóa thì không chen vào giữa được: chia lại khóa cho cả thư mục
            let mut last = end();
            let mut all: Vec<_> = (new.into_iter())
                .map(|e| place(e, &mut last, None))
                .collect();
            all.sort_by_key(|m| stays(&m.entry));
            return all;
        }
        let (mut last, next) = match (before, after) {
            (Some(before), Some(_)) => (
                Some(before.to_owned()),
                keys().filter(|k| *k > before).min(),
            ),
            (None, Some(after)) => (
                keys().filter(|k| *k < after).max().map(str::to_owned),
                Some(after),
            ),
            (_, None) => (end(), None),
        };
        going
            .into_iter()
            .map(|e| place(e, &mut last, next))
            .collect()
    }

    /// Khóa để một dòng mới đứng ngay trước `entry`.
    pub fn key_before(&self, entry: Entry) -> Option<String> {
        let next = self.key_of(entry)?;
        let last = self.entries().map(|(.., k)| k).filter(|k| *k < next).max();
        Some(sort_key_between(last, Some(next)))
    }

    /// Chỗ đang đứng của các dòng này, để Hoàn tác.
    pub fn places(&self, entries: impl IntoIterator<Item = Entry>) -> Vec<Move> {
        let place = |entry| {
            Some(Move {
                entry,
                to: self.parent_of(entry),
                key: self.key_of(entry)?.to_owned(),
            })
        };
        entries.into_iter().filter_map(place).collect()
    }

    /// Hiện ngay kết quả của một lần dời, trước khi kho ghi xong.
    pub fn show_moves(&mut self, moves: &[Move], drop: Option<FolderId>) {
        let up = drop.and_then(|id| self.folder(id)?.parent);
        let Some(p) = &mut self.current else { return };
        for m in moves {
            match m.entry {
                Entry::Folder(id) => {
                    if let Some(f) = p.folders.iter_mut().find(|f| f.id == id) {
                        (f.parent, f.sort_key) = (m.to, m.key.clone());
                    }
                }
                Entry::Item(ItemId::Pdf(id)) => {
                    if let Some(d) = p.pdfs.iter_mut().find(|d| d.id == id) {
                        (d.folder, d.sort_key) = (m.to, m.key.clone());
                    }
                }
                Entry::Item(ItemId::Note(id)) => {
                    if let Some(n) = p.notes.iter_mut().find(|n| n.id == id) {
                        (n.folder, n.sort_key) = (m.to, m.key.clone());
                    }
                }
            }
        }
        if let Some(gone) = drop {
            p.folders.retain(|f| f.id != gone);
            let parents = p.folders.iter_mut().map(|f| &mut f.parent);
            let pdfs = p.pdfs.iter_mut().map(|d| &mut d.folder);
            let notes = p.notes.iter_mut().map(|n| &mut n.folder);
            for at in parents.chain(pdfs).chain(notes) {
                if *at == Some(gone) {
                    *at = up;
                }
            }
        }
        self.sort_rows();
    }

    pub(super) fn sort_rows(&mut self) {
        let Some(p) = &mut self.current else { return };
        p.folders.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
        p.pdfs.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
        p.notes.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
        self.sync_summary();
    }

    /// Áp cây mới từ kho.
    pub fn arrange(&mut self, project: zbook_core::ProjectId, new: Arrangement) {
        if self.project_id() != Some(project) {
            return;
        }
        let newest = new.rev >= self.arranged;
        self.arranged = self.arranged.max(new.rev);
        if let Some(p) = self.current.as_mut().filter(|_| newest) {
            for (id, folder, key) in new.pdfs {
                if let Some(d) = p.pdfs.iter_mut().find(|d| d.id == id) {
                    (d.folder, d.sort_key) = (folder, key);
                }
            }
        }
        self.set_notes(project, new.notes, new.folders, new.rev);
        self.sort_rows();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::MemoryLibrary;
    use std::rc::Rc;
    use zbook_core::{DocId, NoteId, ProjectId};

    fn pdf(id: i64) -> Entry {
        ItemId::Pdf(DocId(id)).into()
    }
    fn note(id: i64) -> Entry {
        ItemId::Note(NoteId(id)).into()
    }
    const A: FolderId = FolderId(1);
    const B: FolderId = FolderId(2);
    const C: FolderId = FolderId(3);

    /// A chứa B; C đứng riêng. PDF 1, 2 ở A; ghi chú 1 ở B.
    fn library() -> Library {
        let service = MemoryLibrary::sample();
        let mut data = service.project(ProjectId(1)).unwrap();
        let folder = |id, parent, name: &'static str, key: &str| FolderItem {
            id,
            parent,
            name: name.into(),
            path: name.into(),
            sort_key: key.into(),
        };
        data.folders = vec![
            folder(A, None, "A", "Zz"),
            folder(B, Some(A), "B", "a0V"),
            folder(C, None, "C", "a2V"),
        ];
        data.pdfs[0].folder = Some(A);
        data.pdfs[1].folder = Some(A);
        data.notes[0].folder = Some(B);
        let mut library = Library::new(Rc::new(service));
        library.show(Some(data));
        library
    }

    #[test]
    fn the_tree_shows_what_is_open() {
        let l = library();
        let rows = |open: &[FolderId], only| -> Vec<(Entry, usize)> {
            let rows = l.tree(open, only).into_iter();
            rows.map(|r| (r.entry, r.depth)).collect()
        };
        let all = rows(&[], None);
        assert_eq!(all.len(), 2 + 4 + 3, "file ở ngoài cũng nằm trong cây");
        assert_eq!(all[0], (Entry::Folder(A), 0));
        assert_eq!(
            rows(&[A, B], None)[..5],
            [
                (Entry::Folder(A), 0),
                (pdf(1), 1),
                (Entry::Folder(B), 1),
                (note(1), 2),
                (pdf(2), 1),
            ]
        );
        assert_eq!(l.folder_path(B), "A / B");
        assert_eq!(
            (l.count_in(A, None), l.count_in(A, Some(Group::Pdf))),
            (3, 2)
        );
        assert_eq!(l.items(Group::Pdf).len(), 6);
        // Lọc PDF: B chỉ có ghi chú nên ẩn, C trống nên còn
        let pdfs = rows(&[A, B, C], Some(Group::Pdf));
        assert!(!pdfs.iter().any(|(e, _)| *e == Entry::Folder(B)));
        assert!(pdfs.iter().any(|(e, _)| *e == Entry::Folder(C)));
        assert!(!pdfs.iter().any(|(e, _)| *e == note(2)));
    }

    #[test]
    fn new_files_go_near_what_is_selected() {
        let mut l = library();
        assert_eq!(l.place_for(Group::Pdf, None), None);
        l.current.as_mut().unwrap().homes = [Some(A), Some(C)];
        let near = |group, at| l.place_for(group, at);
        assert_eq!(near(Group::Pdf, None), Some(A));
        assert_eq!(near(Group::Pdf, Some(pdf(3))), Some(A), "file ở ngoài");
        assert_eq!(near(Group::Note, Some(Entry::Folder(B))), Some(B));
        assert_eq!(near(Group::Pdf, Some(note(1))), Some(B));
        assert_eq!(
            near(Group::Note, Some(note(1))),
            Some(C),
            "B nằm trong nơi của PDF"
        );
        assert_eq!(near(Group::Note, Some(pdf(1))), Some(C));
    }

    #[test]
    fn a_plan_keeps_order_and_refuses_loops() {
        let mut l = library();
        assert!(l.plan(&[Entry::Folder(A)], Spot::Into(Some(B))).is_empty());
        assert!(l.plan(&[pdf(1)], Spot::Into(Some(A))).is_empty());
        // Con đi theo thư mục đang chọn
        assert_eq!(
            l.outermost(&[pdf(1), Entry::Folder(A), pdf(3)]),
            [Entry::Folder(A), pdf(3)]
        );
        let beside = |row, after| Spot::Beside { row, after };
        // Khác loại vẫn xếp cạnh nhau, theo thứ tự đang thấy
        let moves = l.plan(&[pdf(4), note(2), pdf(3)], beside(pdf(1), true));
        l.show_moves(&moves, None);
        assert_eq!(
            l.children(Some(A)),
            [pdf(1), pdf(3), pdf(4), note(2), Entry::Folder(B), pdf(2)]
        );
        // Thả ngay chỗ đang đứng
        assert!(l.plan(&[pdf(3)], beside(pdf(1), true)).is_empty());
        assert!(l.plan(&[pdf(4)], beside(pdf(4), false)).is_empty());
        let moves = l.plan(&[pdf(2), Entry::Folder(B)], beside(pdf(1), false));
        l.show_moves(&moves, None);
        assert_eq!(
            l.children(Some(A)),
            [Entry::Folder(B), pdf(2), pdf(1), pdf(3), pdf(4), note(2)]
        );
        // Dòng làm mốc cũng đang được kéo
        let moves = l.plan(&[pdf(1), pdf(4)], beside(pdf(1), true));
        l.show_moves(&moves, None);
        assert_eq!(l.children(Some(A))[1..5], [pdf(2), pdf(1), pdf(4), pdf(3)]);
    }

    #[test]
    fn rows_with_the_same_key_can_still_be_split() {
        let mut l = library();
        let p = l.current.as_mut().unwrap();
        for d in &mut p.pdfs {
            (d.folder, d.sort_key) = (Some(C), "a5".into());
        }
        let moves = l.plan(
            &[note(2)],
            Spot::Beside {
                row: pdf(2),
                after: true,
            },
        );
        assert_eq!(moves[0].entry, note(2), "dòng đang kéo đứng đầu");
        l.show_moves(&moves, None);
        assert_eq!(l.children(Some(C))[..4], [pdf(1), pdf(2), note(2), pdf(3)]);
    }

    #[test]
    fn dropping_a_folder_lifts_its_rows_and_undo_puts_them_back() {
        let mut l = library();
        let inside = l.children(Some(A));
        let before = l.places(inside);
        l.show_moves(&[], Some(A));
        assert_eq!(l.parent_of(Entry::Folder(B)), None);
        assert_eq!(l.parent_of(pdf(1)), None);
        assert_eq!(before.len(), 3);
        assert!(before.iter().all(|m| m.to == Some(A)));
    }
}
