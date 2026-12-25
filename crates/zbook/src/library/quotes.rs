//! Trích đoạn PDF vào ghi chú, và từ liên kết trong ghi chú tìm lại đoạn đó (07 mục 3.5).

use super::reading::stuck_at;
use super::{Backend, lock};
use anyhow::{Context, Result};
use zbook_core::anchor::{self, Anchor, LinkTarget, Resolved, TextPos, resolve};
use zbook_core::{DocId, PageIx, ProjectId};
use zbook_store::notes::Inserted;
use zbook_store::notes::service::wait;
use zbook_store::page::DocTexts;
use zbook_store::progress::{self, ReadSource};
use zbook_store::{Connection, Error, doc, now_ms, passage};
use zbook_ui::service::{Attempt, Excerpt, QuoteSource, Quoted, SavedAttempt};

/// Neo cho đoạn đang chọn trên trang.
pub(crate) fn capture(
    c: &Connection,
    id: DocId,
    (start, end): (TextPos, TextPos),
) -> zbook_store::Result<Anchor> {
    let hash = doc::get(c, id)?.ok_or(Error::NotFound("PDF"))?.hash;
    Anchor::capture(&DocTexts::new(c, id)?, hash, start, end)
        .ok_or(Error::NotFound("đoạn chữ vừa chọn"))
}

impl Backend {
    pub(super) async fn excerpt(
        &self,
        project: ProjectId,
        id: DocId,
        (start, end): (TextPos, TextPos),
    ) -> Result<Excerpt> {
        let block = self
            .store
            .read(move |c| {
                let d = doc::get(c, id)?.ok_or(Error::NotFound("PDF"))?;
                anchor::excerpt(&DocTexts::new(c, id)?, d.hash, &d.title, start, end)
                    .ok_or(Error::NotFound("đoạn chữ vừa chọn"))
            })
            .await?;
        self.store
            .user(move |c| {
                let pages = (start.page.0..=end.page.0).map(PageIx);
                progress::mark_read(c, id, pages, ReadSource::Mark, now_ms())
            })
            .await?;
        Ok(Excerpt {
            block,
            changed: self.changed(project, vec![id]),
        })
    }

    /// `quote` khác rỗng thì đoạn là câu đó, tìm từ `start`.
    pub(super) async fn mark_stuck(
        &self,
        id: DocId,
        (start, end): (TextPos, TextPos),
        quote: String,
    ) -> Result<i64> {
        let place = self.store.read(move |c| {
            let mut span = (start, end);
            if !quote.is_empty() {
                let texts = DocTexts::new(c, id)?;
                let found = resolve(&texts, start, end, u32::MAX, &quote, "", "");
                span = found
                    .passage()
                    .ok_or(Error::NotFound("câu này trên trang"))?;
            }
            Ok((capture(c, id, span)?, stuck_at(c, id, span)?))
        });
        let (anchor, old) = place.await?;
        if let Some(old) = old {
            return Ok(old);
        }
        let marked = self
            .store
            .user(move |c| passage::mark_stuck(c, &anchor, now_ms()));
        Ok(marked.await?)
    }

    pub(super) async fn save_attempt(
        &self,
        project: ProjectId,
        attempt: Attempt,
    ) -> Result<SavedAttempt> {
        let Attempt { doc, span, .. } = attempt;
        let anchor = self.store.read(move |c| capture(c, doc, span)).await?;
        let saved = self.store.user(move |c| {
            let attempt = passage::Attempt {
                anchor,
                said: attempt.said,
                parent: attempt.parent,
                note: attempt.note,
                headline: attempt.headline,
                result: attempt.result,
            };
            let id = passage::say(c, &attempt, now_ms())?;
            let expressed = passage::expressed(c, project)?;
            Ok(SavedAttempt { id, expressed })
        });
        Ok(saved.await?)
    }

    pub(super) async fn quote_to_companion(
        &self,
        project: ProjectId,
        id: DocId,
        block: String,
    ) -> Result<Quoted> {
        let note = self.companion_note(project, id).await?;
        let _one = lock(&self.sync);
        let to = Self::note_ref(&self.project_now(project)?, &self.note_now(note.id)?);
        let written = wait(self.notes.append(to, block))? == Inserted::Written;
        Ok(Quoted { note, written })
    }

    pub(super) async fn quote_source(
        &self,
        link: LinkTarget,
        quote: String,
    ) -> Result<Option<QuoteSource>> {
        let found = self.store.read(move |c| {
            let Some(id) = doc::find_by_prefix(c, link.doc_prefix)? else {
                return Ok(None);
            };
            let texts = DocTexts::new(c, id)?;
            let (start, end) = (link.start, link.end);
            let place = resolve(&texts, start, end, link.text_rev, &quote, "", "");
            Ok(Some((id, place)))
        });
        let found = found.await.context("không tìm lại được đoạn đã trích")?;
        Ok(found.map(|(doc, place)| match place {
            Resolved::Exact { start, end } | Resolved::Moved { start, end, .. } => QuoteSource {
                doc,
                page: start.page,
                passage: Some((start, end)),
            },
            Resolved::PageOnly(page) => QuoteSource {
                doc,
                page,
                passage: None,
            },
        }))
    }
}
