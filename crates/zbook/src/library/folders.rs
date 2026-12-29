//! Thư mục trong project: dời ghi chú và thư mục trên đĩa qua [`NoteService`](zbook_store::notes::NoteService), rồi
//! ghi vào kho. File PDF không bao giờ bị dời, chỉ đổi chỗ trong cây.
//!
//! Mọi việc ở đây giữ `sync`: lượt quét thư mục không được chạy khi đĩa đã đổi mà kho thì chưa.

use super::{Backend, files, items, lock, notes};
use anyhow::{Context, Result, bail};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use zbook_core::links::{local_links, must_stay};
use zbook_core::{FolderId, ProjectId};
use zbook_store::folder::{self, Folder, Homes};
use zbook_store::notes::service::wait;
use zbook_store::notes::text::{Hash, decode};
use zbook_store::notes::{NoteError, names};
use zbook_store::project::Project;
use zbook_store::{doc, note, note_key};
use zbook_ui::service::{Arrangement, Entry, ItemId, Move, NewFolder};
use zbook_ui::strings;

impl Backend {
    fn folder_now(&self, project: ProjectId, id: FolderId) -> Result<Folder> {
        (self.store.read(move |c| folder::get(c, id)).recv()?)
            .filter(|f| f.project == project)
            .context("thư mục này không còn nữa")
    }

    /// Đường dẫn trong project của một thư mục. `None`: ngay trong thư mục project.
    pub(super) fn dir_of(
        &self,
        project: ProjectId,
        folder: Option<FolderId>,
    ) -> Result<Option<String>> {
        (folder.map(|id| Ok(self.folder_now(project, id)?.rel_path))).transpose()
    }

    /// Cả cây như đang có trong kho.
    pub(super) fn arrangement(&self, p: &Project, missed: Vec<String>) -> Result<Arrangement> {
        let (id, dir) = (p.id, p.folder.clone());
        let mut new = self
            .store
            .read(move |c| {
                let rev = items::next_rev();
                let folders = folder::list(c, id)?;
                let tree = items::Tree::new(&folders);
                let notes = note::list(c, id)?.into_iter();
                let docs = doc::list(c, id)?.into_iter();
                Ok(Arrangement {
                    rev,
                    notes: notes.map(|n| items::note_item(&dir, &tree, n)).collect(),
                    pdfs: docs.map(|d| (d.doc.id, d.folder, d.sort_key)).collect(),
                    folders: tree.items(&dir, folders),
                    missed: Vec::new(),
                })
            })
            .recv()?;
        new.notes = new.notes.into_iter().map(files::check_note).collect();
        new.missed = missed.into_iter().map(Into::into).collect();
        Ok(new)
    }

    pub(super) fn create_folder(
        &self,
        project: ProjectId,
        new: NewFolder,
    ) -> Result<(FolderId, Arrangement)> {
        let _one = lock(&self.sync);
        let p = self.project_now(project)?;
        let parent = self.dir_of(project, new.parent)?;
        let name = names::sanitize(&new.name).unwrap_or_else(|| strings::NEW_FOLDER.to_owned());
        std::fs::create_dir_all(&p.folder)
            .with_context(|| format!("không tạo được {}", p.folder.display()))?;
        let mut made = None;
        for n in 1..1000 {
            let name = match n {
                1 => name.clone(),
                n => format!("{name} ({n})"),
            };
            let rel = folder::join(parent.as_deref(), &name);
            if !folder::is_valid(&rel) {
                bail!("thư mục lồng quá {} cấp", folder::MAX_DEPTH);
            }
            let find = rel.clone();
            let known = self.store.read(move |c| folder::find(c, project, &find));
            if known.recv()?.is_some() {
                continue;
            }
            match wait(self.notes.new_dir(p.folder.clone(), PathBuf::from(&rel))) {
                Ok(()) => {
                    made = Some(rel);
                    break;
                }
                Err(NoteError::NameTaken) => {}
                Err(e) => return Err(e.into()),
            }
        }
        let rel = made.context("không tìm được tên cho thư mục mới")?;
        let (key, again) = (new.key, new.id);
        let id = self
            .store
            .user(move |c| {
                let id = match again {
                    Some(id) => folder::bring_back(c, project, &rel, id)?,
                    None => folder::ensure(c, project, &rel)?,
                };
                if let Some(key) = key {
                    folder::set_sort_key(c, id, &key)?;
                }
                Ok(id)
            })
            .recv()?;
        let moves = new.entries.into_iter().map(|m| Move { to: Some(id), ..m });
        let missed = self.move_all(&p, moves);
        Ok((id, self.arrangement(&p, missed)?))
    }

    pub(super) fn rename_folder(
        &self,
        project: ProjectId,
        id: FolderId,
        name: &str,
    ) -> Result<Arrangement> {
        let _one = lock(&self.sync);
        let p = self.project_now(project)?;
        let f = self.folder_now(project, id)?;
        let name = names::sanitize(name).context("tên này không dùng được")?;
        let to = folder::join(f.parent_path(), &name);
        match self.move_dir(&p, &f, to) {
            Err(e) if matches!(e.downcast_ref(), Some(NoteError::NameTaken)) => {
                bail!("đã có thư mục hoặc file tên “{name}”")
            }
            done => done?,
        }
        self.arrangement(&p, Vec::new())
    }

    pub(super) fn move_entries(
        &self,
        project: ProjectId,
        moves: Vec<Move>,
        drop: Option<FolderId>,
    ) -> Result<Arrangement> {
        let _one = lock(&self.sync);
        let p = self.project_now(project)?;
        let mut missed = self.move_all(&p, moves);
        // Còn thứ chưa dời ra được thì thư mục phải ở lại
        if let Some(id) = drop.filter(|_| missed.is_empty()) {
            missed = self.drop_folder(&p, id)?;
        }
        self.arrangement(&p, missed)
    }

    /// Một dòng hỏng không cản các dòng sau. Trả về lý do của từng dòng hỏng.
    fn move_all(&self, p: &Project, moves: impl IntoIterator<Item = Move>) -> Vec<String> {
        let mut missed = Vec::new();
        for m in moves {
            let entry = m.entry;
            if let Err(e) = self.move_one(p, m) {
                self.log.line(&format!("dời {entry:?}: {e:#}"));
                let name = self.name_of(p.id, entry).unwrap_or_default();
                missed.push(strings::stayed(&name, &format!("{e:#}")));
            }
        }
        missed
    }

    fn name_of(&self, project: ProjectId, entry: Entry) -> Result<String> {
        Ok(match entry {
            Entry::Folder(id) => self.folder_now(project, id)?.name().to_owned(),
            Entry::Item(ItemId::Note(id)) => self.note_now(id)?.title,
            Entry::Item(ItemId::Pdf(id)) => {
                let d = self.store.read(move |c| doc::get(c, id)).recv()?;
                d.context("PDF không còn trong project")?.title
            }
        })
    }

    fn move_one(&self, p: &Project, m: Move) -> Result<()> {
        let (project, key) = (p.id, m.key);
        let dir = self.dir_of(project, m.to)?;
        match m.entry {
            Entry::Item(ItemId::Pdf(id)) => {
                let put = move |c: &_| folder::put_doc(c, project, id, m.to, Some(&key));
                self.store.user(put).recv()?;
            }
            Entry::Item(ItemId::Note(id)) => {
                let n = self.note_now(id)?;
                if n.project != project {
                    bail!("ghi chú này thuộc project khác");
                }
                // Hoàn tác có thể nhắc tới ghi chú đã xóa, mà chỗ cũ của nó nay là một file khác
                if n.removed_at.is_some() {
                    bail!("ghi chú này đã bị xóa");
                }
                if folder::parent(&n.rel_path) != dir.as_deref() {
                    self.carry_note(p, &n, dir.unwrap_or_default())?;
                }
                self.store
                    .user(move |c| note::set_sort_key(c, id, &key))
                    .recv()?;
            }
            Entry::Folder(id) => {
                let f = self.folder_now(project, id)?;
                if f.parent_path() != dir.as_deref() {
                    self.move_dir_free(p, &f, dir.as_deref())?;
                }
                self.store
                    .user(move |c| folder::set_sort_key(c, id, &key))
                    .recv()?;
            }
        }
        Ok(())
    }

    /// Dời file ghi chú vào thư mục `dir`, rỗng là ngay trong project.
    fn carry_note(&self, p: &Project, n: &note::Note, dir: String) -> Result<()> {
        let id = n.id;
        let rel = wait(
            self.notes
                .move_note(Self::note_ref(p, n), PathBuf::from(dir)),
        )?;
        let (rel, title) = notes::rel_and_title(&rel);
        self.store
            .user(move |c| note::rename(c, id, &rel, &title))
            .recv()?;
        Ok(())
    }

    /// Dời thư mục vào `dir`. Tên đã có ở đó thì thêm số, không gộp hai thư mục.
    fn move_dir_free(&self, p: &Project, f: &Folder, dir: Option<&str>) -> Result<()> {
        for n in 1..1000 {
            let name = match n {
                1 => f.name().to_owned(),
                n => format!("{} ({n})", f.name()),
            };
            match self.move_dir(p, f, folder::join(dir, &name)) {
                Err(e) if matches!(e.downcast_ref(), Some(NoteError::NameTaken)) => {}
                done => return done,
            }
        }
        Err(NoteError::NameTaken.into())
    }

    /// Đổi đường dẫn của thư mục, trên đĩa rồi trong kho.
    fn move_dir(&self, p: &Project, f: &Folder, to: String) -> Result<()> {
        if f.rel_path == to {
            return Ok(());
        }
        let (id, project, want) = (f.id, p.id, to.clone());
        let taken = self
            .store
            .read(move |c| {
                folder::check(c, id, &want)?;
                Ok(folder::find(c, project, &want)?.is_some_and(|f| f.id != id))
            })
            .recv()?;
        if taken {
            return Err(NoteError::NameTaken.into());
        }
        wait(self.notes.rename_dir(
            p.folder.clone(),
            p.uuid.clone(),
            PathBuf::from(&f.rel_path),
            PathBuf::from(&to),
        ))?;
        self.store
            .user(move |c| folder::rename(c, id, &to))
            .recv()?;
        Ok(())
    }

    /// Gỡ thư mục. Thứ gì còn bên trong lên một cấp; file lạ thì ở nguyên trên đĩa cùng thư mục thật.
    fn drop_folder(&self, p: &Project, id: FolderId) -> Result<Vec<String>> {
        let project = p.id;
        let f = self.folder_now(project, id)?;
        let up = f.parent_path().map(str::to_owned);
        let rel = f.rel_path.clone();
        let left = self
            .store
            .read(move |c| {
                let up = match &up {
                    Some(dir) => folder::find(c, project, dir)?.map(|f| f.id),
                    None => None,
                };
                let here = |path: &str| folder::parent(path) == Some(rel.as_str());
                let folders = folder::list(c, project)?.into_iter();
                let notes = note::list(c, project)?.into_iter();
                let folders = (folders.filter(|f| here(&f.rel_path)))
                    .map(|f| (Entry::Folder(f.id), f.sort_key));
                let notes = (notes.filter(|n| here(&n.rel_path)))
                    .map(|n| (Entry::Item(ItemId::Note(n.id)), n.sort_key));
                let lift = |(entry, key)| Move { entry, to: up, key };
                Ok(folders.chain(notes).map(lift).collect::<Vec<_>>())
            })
            .recv()?;
        let missed = self.move_all(p, left);
        if !missed.is_empty() {
            return Ok(missed);
        }
        self.store.user(move |c| folder::remove(c, id)).recv()?;
        let dropped = wait(self.notes.drop_dir(p.folder.clone(), f.rel_path.into()));
        if let Err(e) = dropped {
            // Thư mục trống còn trên đĩa thì không hại gì
            self.log.line(&format!("xóa thư mục trống: {e}"));
        }
        Ok(missed)
    }

    /// Project mới có sẵn hai thư mục thường: PDF và Ghi chú. Thư mục đã có ghi chú, như kho của app khác, thì người
    /// dùng đã có cách xếp riêng: để nguyên.
    pub(super) fn furnish(&self, p: &Project) -> Result<()> {
        let _one = lock(&self.sync);
        let mut homes = Homes::default();
        if notes::scan(&p.folder)?.is_empty() {
            homes.pdf = Some(self.home(p, strings::PDF_FOLDER)?.id);
            homes.note = Some(self.home(p, strings::NOTES_FOLDER)?.id);
        }
        let id = p.id;
        self.store
            .user(move |c| folder::set_homes(c, id, homes))
            .recv()?;
        Ok(())
    }

    /// Thư mục tên này, ngay trong project; chưa có thì tạo. Trên đĩa đã có thư mục chỉ khác cách viết, như `pdf`, thì
    /// dùng nó với đúng tên đang có. Tên bị một file hay một liên kết chiếm thì thêm số.
    fn home(&self, p: &Project, name: &'static str) -> Result<Folder> {
        let id = p.id;
        let known = self.store.read(move |c| folder::find(c, id, name)).recv()?;
        if let Some(f) = known {
            return Ok(f);
        }
        let mut there = Vec::new();
        for item in std::fs::read_dir(&p.folder)? {
            let item = item?;
            if let Ok(name) = item.file_name().into_string() {
                there.push((name, item.file_type()?.is_dir()));
            }
        }
        let mut names = (1..1000).map(|n| match n {
            1 => name.to_owned(),
            n => format!("{name} ({n})"),
        });
        let rel = names.find_map(|want| {
            match there.iter().find(|(n, _)| note_key(n) == note_key(&want)) {
                Some((as_written, true)) => Some(as_written.clone()),
                Some((_, false)) => None,
                None => Some(want),
            }
        });
        let rel = rel.context("không tìm được tên cho thư mục mới")?;
        wait(self.notes.new_dir(p.folder.clone(), PathBuf::from(&rel)))?;
        let made = self.store.user(move |c| folder::ensure(c, id, &rel));
        self.folder_now(id, made.recv()?)
    }

    /// Project của bản app còn tách PDF và ghi chú thành hai mục: xếp các file ở ngoài vào hai thư mục có sẵn của
    /// project mới. Thư mục người dùng đã tự xếp thì giữ nguyên. Trả về hai thư mục ấy và câu báo cho người dùng, nếu
    /// có gì đổi chỗ; `None` khi đã xếp từ trước.
    ///
    /// Dừng giữa chừng thì lần mở sau làm tiếp: mỗi file dời xong là đã đúng chỗ, dấu "đã xếp" ghi sau cùng.
    pub(super) fn tidy(&self, p: &Project) -> Result<Option<(Homes, Option<String>)>> {
        let _one = lock(&self.sync);
        let id = p.id;
        let (done, folders, pdfs, all) = self
            .store
            .read(move |c| {
                Ok((
                    folder::is_one_tree(c, id)?,
                    folder::list(c, id)?,
                    folder::loose_docs(c, id)?,
                    note::list(c, id)?,
                ))
            })
            .recv()?;
        if done {
            return Ok(None);
        }
        let loose = |n: &&note::Note| folder::parent(&n.rel_path).is_none();
        let going: Vec<_> = all.iter().filter(loose).cloned().collect();
        let have = |name: &str| {
            folders
                .iter()
                .any(|f| note_key(&f.rel_path) == note_key(name))
        };
        let mut homes = Homes::default();
        if folders.is_empty() || pdfs > 0 || have(strings::PDF_FOLDER) {
            homes.pdf = Some(self.home(p, strings::PDF_FOLDER)?.id);
        }
        let mut into = String::new();
        if folders.is_empty() || !going.is_empty() || have(strings::NOTES_FOLDER) {
            let home = self.home(p, strings::NOTES_FOLDER)?;
            (homes.note, into) = (Some(home.id), home.rel_path);
        }
        let stay = self.held(p, &into, &going, &all)?;
        let (mut moved, mut left) = (0, 0);
        for n in &going {
            if stay.contains(&note_key(&n.rel_path)) {
                left += 1;
            } else if let Err(e) = self.carry_note(p, n, into.clone()) {
                self.log.line(&format!("xếp ghi chú {}: {e:#}", n.id.0));
                left += 1;
            } else {
                moved += 1;
            }
        }
        self.store
            .user(move |c| folder::make_one_tree(c, id, homes))
            .recv()?;
        Ok(Some((homes, strings::tidied(pdfs, moved, left))))
    }

    /// Những ghi chú trong `going` phải ở lại thay vì vào `into`: còn chữ trong nháp, là liên kết, trùng tên với ghi
    /// chú đã có ở đó, hoặc dời đi thì có link tới file khác bị hỏng.
    fn held(
        &self,
        p: &Project,
        into: &str,
        going: &[note::Note],
        all: &[note::Note],
    ) -> Result<BTreeSet<String>> {
        let mut stay: BTreeSet<String> = self.drafted(p)?.into_iter().collect();
        let names: Vec<String> = going.iter().map(|n| note_key(&n.rel_path)).collect();
        let mut there = BTreeSet::new();
        if !going.is_empty() {
            match std::fs::read_dir(p.folder.join(into)) {
                Ok(items) => {
                    for item in items {
                        there.insert(note_key(&item?.file_name().to_string_lossy()));
                    }
                }
                // Thư mục chỉ còn trong kho: dời ghi chú đầu tiên vào thì nó được tạo lại
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        for n in going {
            let is_link = |m: std::fs::Metadata| m.is_symlink();
            if there.contains(&note_key(&n.rel_path))
                || std::fs::symlink_metadata(p.folder.join(&n.rel_path)).is_ok_and(is_link)
            {
                stay.insert(note_key(&n.rel_path));
            }
        }
        let mut links = Vec::new();
        for n in all {
            let me = note_key(&n.rel_path);
            let Ok(bytes) = std::fs::read(p.folder.join(&n.rel_path)) else {
                stay.insert(me);
                continue;
            };
            let Some((text, _)) = decode(&bytes) else {
                continue;
            };
            let dir = folder::parent(&n.rel_path).unwrap_or_default();
            for to in local_links(&text, dir) {
                let key = note_key(&to);
                if names.contains(&key) || p.folder.join(&to).exists() {
                    links.push((me.clone(), key));
                }
            }
        }
        // Ghi chú ở lại vì lý do khác cũng giữ những ghi chú nối với nó
        let going: Vec<String> = names.into_iter().filter(|n| !stay.contains(n)).collect();
        stay.extend(must_stay(&going, &links));
        Ok(stay)
    }

    /// Thư mục vừa bị đổi tên hoặc dời bằng app khác: nhận ra nhờ ghi chú bên trong, để PDF và thứ tự đi theo. `names`
    /// là các ghi chú đang có trên đĩa.
    pub(super) fn folders_moved(&self, p: &Project, names: &[String]) -> Result<()> {
        let id = p.id;
        let (mut folders, notes) = self
            .store
            .read(move |c| Ok((folder::list(c, id)?, note::list(c, id)?)))
            .recv()?;
        folders.sort_by_key(|f| f.rel_path.split('/').count());
        for f in &folders {
            // Thư mục cha đã đi thì thư mục này đi theo rồi
            let Ok(f) = self.folder_now(id, f.id) else {
                continue;
            };
            if p.folder.join(&f.rel_path).exists() {
                continue;
            }
            let Some(to) = notes.iter().find_map(|n| {
                let tail = n.rel_path.strip_prefix(&f.rel_path)?;
                let hash = n.content_hash.filter(|_| tail.starts_with('/'))?;
                names.iter().find_map(|name| {
                    let dir = name.strip_suffix(tail).filter(|d| !d.is_empty())?;
                    let known = folders.iter().any(|f| f.rel_path == dir);
                    let bytes = std::fs::read(p.folder.join(name)).ok()?;
                    let same = !known && !bytes.is_empty() && Hash::of(&bytes).0 == hash;
                    same.then(|| dir.to_owned())
                })
            }) else {
                continue;
            };
            let folder = f.id;
            let moved = self.store.user(move |c| folder::rename(c, folder, &to));
            if let Err(e) = moved.recv() {
                self.log.line(&format!("theo thư mục vừa dời: {e}"));
            }
            for n in &notes {
                let now = self.note_now(n.id)?;
                if now.rel_path != n.rel_path {
                    let follow = self
                        .notes
                        .follow(Self::note_ref(p, &now), n.rel_path.clone().into());
                    if let Err(e) = wait(follow) {
                        self.log.line(&format!("theo ghi chú vừa dời: {e}"));
                    }
                }
            }
        }
        Ok(())
    }

    /// Mỗi ghi chú đều có dòng cho thư mục của nó; thư mục trống đã mất trên đĩa thì bỏ.
    pub(super) fn settle_folders(&self, p: &Project) -> Result<()> {
        let (id, dir) = (p.id, p.folder.clone());
        let add = move |c: &_| {
            for n in note::list(c, id)? {
                if let Some(at) = folder::parent(&n.rel_path)
                    && folder::is_valid(at)
                    && folder::find(c, id, at)?.is_none()
                {
                    folder::ensure(c, id, at)?;
                }
            }
            folder::empty(c, id)
        };
        let gone = |list: &[Folder], dir: &Path| {
            let gone = list.iter().filter(|f| !dir.join(&f.rel_path).exists());
            gone.map(|f| f.id).collect::<Vec<_>>()
        };
        let mut lost = gone(&self.store.user(add).recv()?, &dir);
        while !lost.is_empty() {
            let left = self.store.user(move |c| {
                for id in lost {
                    folder::remove(c, id)?;
                }
                folder::empty(c, id)
            });
            lost = gone(&left.recv()?, &dir);
        }
        Ok(())
    }
}
