//! Cây thư mục trong sidebar: các dòng đang thấy, chỗ của từng dòng, và việc dời chúng.

use super::library::{Group, Library};
use crate::service::*;
use gpui::SharedString;
use zbook_core::FolderId;
use zbook_core::workspace::sort_key_between;

/// Ba phần của sidebar, từ trên xuống.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Tree,
    /// File chưa xếp vào thư mục nào.
    Loose(Group),
}

impl Section {
    pub const ALL: [Self; 3] = [
        Self::Tree,
        Self::Loose(Group::Pdf),
        Self::Loose(Group::Note),
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Tree => 0,
            Self::Loose(group) => 1 + group.index(),
        }
    }
}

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

    /// Mọi thứ nằm trực tiếp trong thư mục: thư mục con, PDF, rồi ghi chú.
    pub fn children(&self, folder: Option<FolderId>) -> Vec<Entry> {
        let Some(p) = &self.current else {
            return Vec::new();
        };
        let folders = p.folders.iter().filter(|f| f.parent == folder);
        let pdfs = p.pdfs.iter().filter(|d| d.folder == folder);
        let notes = p.notes.iter().filter(|n| n.folder == folder);
        (folders.map(|f| Entry::Folder(f.id)))
            .chain(pdfs.map(|d| ItemId::Pdf(d.id).into()))
            .chain(notes.map(|n| ItemId::Note(n.id).into()))
            .collect()
    }

    /// Các dòng cùng loại, cùng thư mục với dòng này, tính cả nó.
    pub fn siblings(&self, entry: Entry) -> Vec<Entry> {
        let mut rows = self.children(self.parent_of(entry));
        rows.retain(|e| e.same_kind(entry));
        rows
    }

    /// Số file bên trong, ở mọi cấp.
    pub fn count_in(&self, folder: FolderId) -> usize {
        let inside = |at: Option<FolderId>| self.chain(at).contains(&folder);
        let Some(p) = &self.current else { return 0 };
        p.pdfs.iter().filter(|d| inside(d.folder)).count()
            + p.notes.iter().filter(|n| inside(n.folder)).count()
    }

    /// Các dòng của cây khi những thư mục này đang mở.
    pub fn tree(&self, open: &[FolderId]) -> Vec<Row> {
        fn walk(
            library: &Library,
            parent: Option<FolderId>,
            depth: usize,
            open: &[FolderId],
            out: &mut Vec<Row>,
        ) {
            for entry in library.children(parent) {
                let folder = entry.folder();
                if folder.is_none() && parent.is_none() {
                    continue;
                }
                let is_open = folder.is_some_and(|id| open.contains(&id));
                out.push(Row {
                    entry,
                    depth,
                    parent,
                    open: is_open,
                });
                if is_open {
                    walk(library, folder, depth + 1, open, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(self, None, 0, open, &mut out);
        out
    }

    /// Các dòng của một phần trong sidebar.
    pub fn section(&self, section: Section, open: &[FolderId]) -> Vec<Row> {
        match section {
            Section::Tree => self.tree(open),
            Section::Loose(group) => (self.loose(group).into_iter())
                .map(|item| Row {
                    entry: item.into(),
                    depth: 0,
                    parent: None,
                    open: false,
                })
                .collect(),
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

    /// Khóa của mọi dòng cùng loại trong project, trừ các dòng đang dời, tăng dần.
    fn keys_like(&self, entry: Entry, moving: &[Entry]) -> Vec<&str> {
        let Some(p) = &self.current else {
            return Vec::new();
        };
        let stays = |e: Entry| !moving.contains(&e);
        let mut keys: Vec<&str> = match entry {
            Entry::Folder(_) => (p.folders.iter())
                .filter(|f| stays(Entry::Folder(f.id)))
                .map(|f| f.sort_key.as_str())
                .collect(),
            Entry::Item(ItemId::Pdf(_)) => (p.pdfs.iter())
                .filter(|d| stays(ItemId::Pdf(d.id).into()))
                .map(|d| d.sort_key.as_str())
                .collect(),
            Entry::Item(ItemId::Note(_)) => (p.notes.iter())
                .filter(|n| stays(ItemId::Note(n.id).into()))
                .map(|n| n.sort_key.as_str())
                .collect(),
        };
        keys.sort_unstable();
        keys
    }

    /// Có dời được thư mục này vào chỗ đó không: không vào chính nó hay thư mục con của nó.
    pub fn fits(&self, entry: Entry, to: Option<FolderId>) -> bool {
        entry
            .folder()
            .is_none_or(|id| !self.chain(to).contains(&id))
    }

    /// Tính chỗ mới cho một nhóm dòng, giữ thứ tự giữa chúng. Dòng không cần dời hoặc không vào được đó thì bỏ ra.
    pub fn plan(&self, entries: &[Entry], spot: Spot) -> Vec<Move> {
        let entries = self.outermost(entries);
        let to = match spot {
            Spot::Into(to) => to,
            Spot::Beside { row, .. } => self.parent_of(row),
        };
        let mut out: Vec<Move> = Vec::new();
        // Khóa nằm sát dòng làm mốc trong cả project, không chỉ trong thư mục: hai dòng khác thư mục không bao giờ trùng
        // khóa, nên sau này gom chung vẫn còn thứ tự.
        for entry in &entries {
            if !self.fits(*entry, to) || self.entry_title(*entry).is_none() {
                continue;
            }
            let same_place = self.parent_of(*entry) == to;
            let last = out.iter().rev().find(|m| m.entry.same_kind(*entry));
            let last = last.map(|m| m.key.clone());
            let keys = self.keys_like(*entry, &entries);
            let key = match spot {
                Spot::Beside { row, after } if row.same_kind(*entry) && !entries.contains(&row) => {
                    let Some(mark) = self.key_of(row) else {
                        continue;
                    };
                    let next = keys.iter().copied().find(|k| *k > mark);
                    let before = keys.iter().copied().rev().find(|k| *k < mark);
                    match (after, last) {
                        (true, None) => sort_key_between(Some(mark), next),
                        (true, Some(last)) => sort_key_between(Some(&last), next),
                        (false, None) => sort_key_between(before, Some(mark)),
                        (false, Some(last)) => sort_key_between(Some(&last), Some(mark)),
                    }
                }
                _ if same_place => continue,
                _ => {
                    let last = last.as_deref().max(keys.last().copied());
                    sort_key_between(last, None)
                }
            };
            out.push(Move {
                entry: *entry,
                to,
                key,
            });
        }
        // Thả lại đúng chỗ cũ
        let order = |moved: &[Move]| self.order_after(moved);
        let unchanged = out.iter().all(|m| self.parent_of(m.entry) == m.to);
        if unchanged && order(&out) == order(&[]) {
            out.clear();
        }
        out
    }

    /// Thứ tự của mọi dòng khi đã áp các lần dời này.
    fn order_after(&self, moves: &[Move]) -> Vec<Entry> {
        let Some(p) = &self.current else {
            return Vec::new();
        };
        let folders = p.folders.iter().map(|f| (Entry::Folder(f.id), &f.sort_key));
        let pdfs = (p.pdfs.iter()).map(|d| (Entry::Item(ItemId::Pdf(d.id)), &d.sort_key));
        let notes = (p.notes.iter()).map(|n| (Entry::Item(ItemId::Note(n.id)), &n.sort_key));
        let key = |(entry, key)| {
            let moved = moves.iter().find(|m| m.entry == entry);
            (entry, moved.map_or(key, |m| &m.key).clone())
        };
        let sorted = |mut all: Vec<(Entry, String)>| {
            all.sort_by(|a, b| a.1.cmp(&b.1));
            all.into_iter().map(|(e, _)| e).collect::<Vec<_>>()
        };
        [
            sorted(folders.map(key).collect()),
            sorted(pdfs.map(key).collect()),
            sorted(notes.map(key).collect()),
        ]
        .concat()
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
        self.arranged = self.arranged.max(new.rev);
        if let Some(p) = &mut self.current {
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
            folder(A, None, "A", "a0"),
            folder(B, Some(A), "B", "a1"),
            folder(C, None, "C", "a2"),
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
        let rows = |open: &[FolderId]| -> Vec<(Entry, usize)> {
            let rows = l.tree(open).into_iter();
            rows.map(|r| (r.entry, r.depth)).collect()
        };
        assert_eq!(rows(&[]), [(Entry::Folder(A), 0), (Entry::Folder(C), 0)]);
        assert_eq!(
            rows(&[A, B]),
            [
                (Entry::Folder(A), 0),
                (Entry::Folder(B), 1),
                (note(1), 2),
                (pdf(1), 1),
                (pdf(2), 1),
                (Entry::Folder(C), 0),
            ]
        );
        assert_eq!(l.folder_path(B), "A / B");
        assert_eq!(l.count_in(A), 3);
        assert!(!l.loose(Group::Pdf).contains(&ItemId::Pdf(DocId(1))));
        assert_eq!(l.items(Group::Pdf).len(), 6);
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
        let moves = l.plan(&[pdf(4), note(2), pdf(3)], beside(pdf(1), true));
        l.show_moves(&moves, None);
        assert_eq!(
            l.children(Some(A)),
            [Entry::Folder(B), pdf(1), pdf(4), pdf(3), pdf(2), note(2)]
        );
        // Thả ngay chỗ đang đứng
        assert!(l.plan(&[pdf(4)], beside(pdf(1), true)).is_empty());
        assert!(l.plan(&[pdf(4)], beside(pdf(4), false)).is_empty());
        let moves = l.plan(&[pdf(2), pdf(3)], beside(pdf(1), false));
        l.show_moves(&moves, None);
        let pdfs: Vec<_> = l.children(Some(A))[1..5].to_vec();
        assert_eq!(pdfs, [pdf(2), pdf(3), pdf(1), pdf(4)]);
    }

    #[test]
    fn dropping_a_folder_lifts_its_rows_and_undo_puts_them_back() {
        let mut l = library();
        let inside = l.children(Some(A));
        let before = l.places(inside);
        l.show_moves(&[], Some(A));
        assert_eq!(l.tree(&[]).len(), 2);
        assert_eq!(l.parent_of(Entry::Folder(B)), None);
        assert_eq!(l.parent_of(pdf(1)), None);
        assert_eq!(before.len(), 3);
        assert!(before.iter().all(|m| m.to == Some(A)));
    }
}
