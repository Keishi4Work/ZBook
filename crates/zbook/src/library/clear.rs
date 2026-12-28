//! Xóa dữ liệu học của một PDF: xem đang có gì, rồi xóa đúng phần người dùng chọn.

use super::{Backend, lock};
use anyhow::{Context, Result};
use zbook_core::anchor::scan_note;
use zbook_core::{DocId, ProjectId};
use zbook_store::clear::{self, Kinds};
use zbook_store::note::Note;
use zbook_store::notes::text::decode;
use zbook_store::project::Project;
use zbook_store::{Error, doc, note, note_key, passage, project};
use zbook_ui::service::{BookClear, BookCleared, BookData};

/// Ghi chú của một project có nhắc tới một PDF.
#[derive(Default)]
struct About {
    /// Không nhắc sách nào khác, và mọi chữ đã nằm trong file.
    only: Vec<Note>,
    kept: Vec<Note>,
}

impl Backend {
    pub(super) async fn book_data(&self, project: ProjectId, id: DocId) -> Result<BookData> {
        let p = self.project_now(project)?;
        let about = {
            let _one = lock(&self.sync);
            self.notes_about(&p, id)?
        };
        let found = self.store.read(move |c| {
            let mut elsewhere = Vec::new();
            for other in doc::projects_of(c, id)? {
                if other != project {
                    elsewhere.extend(project::get(c, other)?.map(|p| p.name));
                }
            }
            Ok((clear::kept(c, id)?, elsewhere))
        });
        let (kept, elsewhere) = found.await?;
        Ok(BookData {
            highlights: kept.highlights,
            stuck: kept.stuck,
            read_pages: kept.read_pages,
            progress: kept.progress,
            attempts: kept.attempts,
            turns: kept.turns,
            speech: 0,
            notes: (about.only.into_iter())
                .map(|n| (n.id, n.title.into()))
                .collect(),
            kept_notes: about.kept.into_iter().map(|n| n.title.into()).collect(),
            elsewhere: elsewhere.into_iter().map(Into::into).collect(),
        })
    }

    pub(super) async fn clear_book(
        &self,
        project: ProjectId,
        id: DocId,
        what: BookClear,
    ) -> Result<BookCleared> {
        let p = self.project_now(project)?;
        let kinds = Kinds {
            marks: what.marks,
            progress: what.progress,
            ai: what.ai,
        };
        // Kho trước: lỗi ở đây thì chưa có gì mất. Sau đó ghi chú nào không xóa được thì kể tên
        let cleared = self.store.user(move |c| {
            clear::clear(c, id, kinds)?;
            passage::expressed(c, project)
        });
        let expressed = cleared.await?;
        let (mut trashed, mut missed) = (Vec::new(), Vec::new());
        if !what.notes.is_empty() {
            let _one = lock(&self.sync);
            // Từ lúc hộp hỏi hiện ra, ghi chú có thể vừa thêm trích dẫn của sách khác
            let about = self.notes_about(&p, id).unwrap_or_else(|e| {
                self.log.line(&format!("xem lại ghi chú: {e:#}"));
                About::default()
            });
            for note in what.notes {
                let same = about.only.iter().find(|n| n.id == note);
                match same.map(|n| self.trash(&p, n)) {
                    Some(Ok(())) => trashed.push(note),
                    failed => {
                        if let Some(Err(e)) = failed {
                            self.log.line(&format!("xóa ghi chú: {e:#}"));
                        }
                        // Đã bị xóa ở nơi khác thì không còn gì để báo
                        missed.extend(self.note_now(note).ok().filter(|n| n.removed_at.is_none()));
                    }
                }
            }
        }
        if let Err(e) = self.tell_pdf(id) {
            self.log.line(&format!("báo PDF {}: {e:#}", id.0));
        }
        Ok(BookCleared {
            item: self.changed(project, vec![id]).pop(),
            trashed,
            missed: missed.into_iter().map(|n| n.title.into()).collect(),
            expressed,
        })
    }

    /// Đọc thẳng file, vì chỉ mục có thể còn chậm hơn chữ vừa lưu. Bên gọi phải đang giữ `sync`.
    fn notes_about(&self, p: &Project, id: DocId) -> Result<About> {
        self.notes.flush();
        let drafted = self.drafted(p)?;
        let project = p.id;
        let found = self.store.read(move |c| {
            let hash = doc::get(c, id)?.ok_or(Error::NotFound("PDF"))?.hash;
            // Ghi chú viết trước lần thay file còn mang hash cũ
            let mut mine: Vec<_> = doc::old_hashes(c, id)?.iter().map(|h| h.prefix()).collect();
            mine.push(hash.prefix());
            Ok((mine, doc::list(c, project)?, note::list(c, project)?))
        });
        let (mine, docs, notes) = found.recv().context("không đọc được danh sách ghi chú")?;
        let mut about = About::default();
        for n in notes {
            let companion = |own: bool| {
                (docs.iter()).any(|d| (d.doc.id == id) == own && d.companion_note == Some(n.id))
            };
            let bytes = std::fs::read(p.folder.join(&n.rel_path)).ok();
            let text = bytes.as_deref().and_then(decode).map(|(text, _)| text);
            let links = scan_note(text.as_deref().unwrap_or_default());
            let ours = |l: &zbook_core::anchor::NoteLink| mine.contains(&l.target.doc_prefix);
            if !companion(true) && !links.iter().any(ours) {
                continue;
            }
            let keep = text.is_none()
                || companion(false)
                || !links.iter().all(ours)
                || drafted.contains(&note_key(&n.rel_path));
            if keep {
                &mut about.kept
            } else {
                &mut about.only
            }
            .push(n);
        }
        Ok(about)
    }
}
