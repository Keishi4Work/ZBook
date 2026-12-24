//! Tìm đoạn cho câu hỏi tự gõ, trên chỉ mục của kho. Chỉ đọc.

use async_trait::async_trait;
use zbook_ai::backend::AiError;
use zbook_ai::retrieve::{PageText, Pages, PassageSource};
use zbook_core::ProjectId;
use zbook_core::gate::SourceRef;
use zbook_core::text::lines::join_lines;
use zbook_core::text::quality::{Lang, guess_lang};
use zbook_store::{Store, evidence};

pub struct StoreSource {
    pub store: Store,
    pub project: ProjectId,
}

fn failed(error: zbook_store::Error) -> AiError {
    AiError::Source(error.to_string())
}

#[async_trait]
impl PassageSource for StoreSource {
    async fn search(
        &self,
        terms: &[String],
        pages: Pages,
        limit: usize,
    ) -> Result<Vec<PageText>, AiError> {
        let (project, terms) = (self.project, terms.to_vec());
        let read_only = pages == Pages::ReadOnly;
        let found = self
            .store
            .read(move |c| evidence::pages(c, project, &terms, read_only, limit));
        let found = found.await.map_err(failed)?.into_iter();
        Ok(found
            .map(|e| PageText {
                source: SourceRef {
                    doc: e.doc,
                    page: e.page,
                    is_read: e.is_read,
                },
                text: join_lines(&e.text),
            })
            .collect())
    }

    async fn frequency(&self, terms: &[String]) -> Result<(Vec<u32>, u32), AiError> {
        let (project, terms) = (self.project, terms.to_vec());
        let found = self
            .store
            .read(move |c| evidence::frequency(c, project, &terms));
        found.await.map_err(failed)
    }

    async fn has_other_language(&self, question: &str) -> Result<bool, AiError> {
        // Câu quá ngắn để đoán thì coi là tiếng Việt, thứ tiếng người dùng gõ hằng ngày
        let lang = guess_lang(question).unwrap_or(Lang::Vi);
        let project = self.project;
        let found = self
            .store
            .read(move |c| evidence::has_other_language(c, project, lang));
        found.await.map_err(failed)
    }
}
