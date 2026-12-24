//! Trích đoạn PDF vào ghi chú, và từ liên kết trong ghi chú tìm lại đoạn đó (07 mục 3.5).

use super::{Backend, lock};
use anyhow::{Context, Result};
use zbook_core::anchor::{self, LinkTarget, Resolved, TextPos, resolve};
use zbook_core::{DocId, PageIx, ProjectId};
use zbook_store::notes::Inserted;
use zbook_store::notes::service::wait;
use zbook_store::page::DocTexts;
use zbook_store::progress::{self, ReadSource};
use zbook_store::{Error, doc, now_ms};
use zbook_ui::service::{Excerpt, QuoteSource, Quoted};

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
