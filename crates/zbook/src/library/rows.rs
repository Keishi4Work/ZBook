//! Đọc hàng từ kho rồi đối chiếu với đĩa. [`Backend`](super::Backend) và [`StoreSink`](super::sink::StoreSink) dùng
//! chung, nên một PDF không hiện hai trạng thái khác nhau tùy đường báo.

use super::{files, items, lock};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use zbook_core::{DocId, ProjectId};
use zbook_store::{Result, Store, doc};
use zbook_ui::service::{DocStatus, PdfItem, ProjectData};

/// PDF có file nhưng không đọc tiếp từ file đó được.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// File ở đây khác nội dung app đã đọc. Chờ người dùng chọn: dùng bản này, hay chỉ ra bản cũ.
    Changed(PathBuf),
    Unreadable(String),
}

#[derive(Clone)]
pub struct Rows {
    store: Store,
    /// Không ghi vào kho, để lần mở sau thử lại.
    troubles: Arc<Mutex<BTreeMap<DocId, Trouble>>>,
    /// PDF mà lần báo gần nhất là không thấy file.
    absent: Arc<Mutex<HashSet<DocId>>>,
    /// PDF mà hàng của nó đang hiện là không đọc được, kèm nút thử lại.
    retry: Arc<Mutex<HashSet<DocId>>>,
}

impl Rows {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            troubles: Arc::default(),
            absent: Arc::default(),
            retry: Arc::default(),
        }
    }

    /// `true` khi khác lần ghi trước.
    pub fn set_trouble(&self, id: DocId, why: Option<Trouble>) -> bool {
        let mut troubles = lock(&self.troubles);
        let old = match why.clone() {
            Some(why) => troubles.insert(id, why),
            None => troubles.remove(&id),
        };
        old != why
    }

    pub fn trouble(&self, id: DocId) -> Option<Trouble> {
        lock(&self.troubles).get(&id).cloned()
    }

    /// Lần báo gần nhất nói là không thấy file.
    pub fn was_absent(&self, id: DocId) -> bool {
        lock(&self.absent).contains(&id)
    }

    /// Hàng của nó đang mời người dùng thử lại.
    pub fn has_retry(&self, id: DocId) -> bool {
        lock(&self.retry).contains(&id)
    }

    pub fn pdf(&self, project: ProjectId, id: DocId) -> Result<Option<PdfItem>> {
        let item = self
            .store
            .read(move |c| items::pdf(c, project, id, items::next_rev()))
            .recv()?;
        Ok(item.map(|item| self.check(item)))
    }

    /// Hàng của PDF này ở mọi project đang có nó.
    pub fn everywhere(&self, id: DocId) -> Result<Vec<(ProjectId, PdfItem)>> {
        let rows = self
            .store
            .read(move |c| {
                let rev = items::next_rev();
                let mut rows = Vec::new();
                for project in doc::projects_of(c, id)? {
                    rows.extend(items::pdf(c, project, id, rev)?.map(|item| (project, item)));
                }
                Ok(rows)
            })
            .recv()?;
        Ok(rows
            .into_iter()
            .map(|(project, item)| (project, self.check(item)))
            .collect())
    }

    pub fn project(&self, id: ProjectId) -> Result<ProjectData> {
        let mut data = self.store.read(move |c| items::project(c, id)).recv()?;
        data.summary = files::check_folder(data.summary);
        data.pdfs = data.pdfs.into_iter().map(|p| self.check(p)).collect();
        data.notes = data.notes.into_iter().map(files::check_note).collect();
        Ok(data)
    }

    fn check(&self, mut item: PdfItem) -> PdfItem {
        let trouble = self.trouble(item.id);
        let (mut absent, mut retry) = (false, false);
        if let Some(Trouble::Changed(path)) = &trouble
            && path.is_file()
        {
            item.path.clone_from(path);
            item.status = DocStatus::Changed;
        } else if !item.path.is_file() && !self.use_other_copy(&mut item) {
            absent = true;
            item.status = match files::drive_off(&item.path) {
                Some(name) => DocStatus::DriveOff(name),
                None => DocStatus::Missing,
            };
        } else if !matches!(item.status, DocStatus::Ready | DocStatus::Locked)
            && let Some(Trouble::Unreadable(why)) = trouble
        {
            retry = true;
            item.status = DocStatus::Broken(why.into());
        }
        for (ids, now) in [(&self.absent, absent), (&self.retry, retry)] {
            let mut ids = lock(ids);
            if now {
                ids.insert(item.id);
            } else {
                ids.remove(&item.id);
            }
        }
        item
    }

    /// Cùng nội dung có thể đã được thấy ở nhiều nơi; nơi mới nhất mất thì nơi khác vẫn đọc được.
    fn use_other_copy(&self, item: &mut PdfItem) -> bool {
        let id = item.id;
        let paths = self.store.read(move |c| doc::paths(c, id)).recv();
        let found = paths
            .unwrap_or_default()
            .into_iter()
            .find(|p| std::fs::metadata(&p.path).is_ok_and(|m| m.is_file() && m.len() == p.size));
        found.map(|p| item.path = p.path).is_some()
    }
}
