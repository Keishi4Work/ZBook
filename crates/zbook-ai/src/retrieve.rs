//! Tìm đoạn khi người học tự gõ câu hỏi (`docs/07` mục 9.6). Không gọi model.

use std::collections::HashSet;

use async_trait::async_trait;
use zbook_core::gate::{Hit, Passage, SourceRef};
use zbook_core::verify::{is_question_filler, words};

use crate::backend::AiError;

/// Số trang mỗi truy vấn.
pub const PAGES: usize = 20;
/// Độ dài một đoạn trích, theo ký tự.
pub const WINDOW: usize = 1_200;

#[derive(Clone, Debug, PartialEq)]
pub struct PageText {
    pub source: SourceRef,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pages {
    ReadOnly,
    All,
}

/// Chỗ `zbook` nối vào chỉ mục của `zbook-store`. Không có hàm ghi nào.
#[async_trait]
pub trait PassageSource: Send + Sync {
    /// Các trang có ít nhất một từ khóa, xếp theo bm25. Từ khóa đã bỏ dấu; từ ghép là cụm liền nhau.
    async fn search(
        &self,
        terms: &[String],
        pages: Pages,
        limit: usize,
    ) -> Result<Vec<PageText>, AiError>;
    /// Số trang chứa từng từ khóa, và tổng số trang của project.
    async fn frequency(&self, terms: &[String]) -> Result<(Vec<u32>, u32), AiError>;
    /// Project có tài liệu khác ngôn ngữ với câu hỏi không.
    async fn has_other_language(&self, question: &str) -> Result<bool, AiError>;
}

/// Âm tiết đơn và cặp âm tiết liền nhau, vì từ tiếng Việt thường gồm hai âm tiết.
/// Cặp chỉ ghép hai âm tiết không bị từ hỏi hay từ dừng chen giữa.
pub fn keywords(question: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |t: String| {
        if !out.contains(&t) {
            out.push(t);
        }
    };
    let mut last: Option<String> = None;
    for w in words(question) {
        if is_question_filler(&w) {
            last = None;
            continue;
        }
        if let Some(l) = last {
            add(format!("{l} {w}"));
        }
        add(w.clone());
        last = Some(w);
    }
    out
}

struct Term {
    words: Vec<String>,
    weight: f32,
}

fn weigh(terms: &[String], frequency: &[u32], total: u32) -> Vec<Term> {
    let one = |(t, &df): (&String, &u32)| {
        let words: Vec<String> = t.split(' ').map(str::to_owned).collect();
        // Cặp không có ở đâu cả thường là hai từ đứng cạnh nhau tình cờ, không phải một khái niệm.
        let keep = words.len() == 1 || df > 0;
        keep.then(|| Term {
            weight: ((total as f32 + 1.0) / (df as f32 + 0.5)).ln().max(0.1),
            words,
        })
    };
    terms.iter().zip(frequency).filter_map(one).collect()
}

fn coverage(text: &[String], terms: &[Term]) -> f32 {
    let total: f32 = terms.iter().map(|t| t.weight).sum();
    if total == 0.0 {
        return 0.0;
    }
    let single: HashSet<&String> = text.iter().collect();
    let has = |t: &Term| match t.words.as_slice() {
        [w] => single.contains(w),
        ws => text.windows(ws.len()).any(|x| x == ws),
    };
    terms
        .iter()
        .filter(|t| has(t))
        .map(|t| t.weight)
        .sum::<f32>()
        / total
}

/// Cửa sổ có nhiều từ khóa nhất trong trang, cắt ở ranh giới câu.
fn best_window(page: PageText, terms: &[Term]) -> Hit {
    let spans = zbook_core::verify::split_sentences(&page.text);
    let mut best = (0.0, 0..page.text.len());
    if page.text.chars().count() > WINDOW {
        best.0 = -1.0;
        for (i, first) in spans.iter().enumerate() {
            let fits = |r: &&std::ops::Range<usize>| {
                page.text[first.start..r.end].chars().count() <= WINDOW
            };
            let end = spans[i..]
                .iter()
                .take_while(fits)
                .last()
                .unwrap_or(first)
                .end;
            let score = coverage(&words(&page.text[first.start..end]), terms);
            if score > best.0 {
                best = (score, first.start..end);
            }
        }
    } else {
        best.0 = coverage(&words(&page.text), terms);
    }
    Hit {
        coverage: best.0.max(0.0),
        passage: Passage {
            source: page.source,
            text: page.text[best.1].to_owned(),
        },
    }
}

/// Hai truy vấn riêng: gộp làm một thì trang chưa đọc có thể chiếm hết chỗ của trang đã đọc.
pub async fn hits(source: &dyn PassageSource, terms: &[String]) -> Result<Vec<Hit>, AiError> {
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let (frequency, total) = source.frequency(terms).await?;
    let weighed = weigh(terms, &frequency, total);
    let mut pages = source.search(terms, Pages::ReadOnly, PAGES).await?;
    for p in source.search(terms, Pages::All, PAGES).await? {
        if !pages.iter().any(|q| q.source == p.source) {
            pages.push(p);
        }
    }
    Ok(pages
        .into_iter()
        .map(|p| best_window(p, &weighed))
        .collect())
}

/// Tìm bằng các thuật ngữ model gợi ý. Danh sách có cả tiếng Việt lẫn tiếng Anh nên một trang chỉ khớp
/// được một phần; đủ căn cứ là có ít nhất hai thuật ngữ, hoặc một thuật ngữ nhiều từ.
pub async fn hits_for_terms(
    source: &dyn PassageSource,
    terms: &[String],
) -> Result<Vec<Hit>, AiError> {
    let terms: Vec<String> = terms
        .iter()
        .map(|t| words(t).join(" "))
        .filter(|t| !t.is_empty())
        .collect();
    let mut out = hits(source, &terms).await?;
    for h in &mut out {
        let text = words(&h.passage.text);
        let found: Vec<Vec<&str>> = terms
            .iter()
            .map(|t| t.split(' ').collect::<Vec<_>>())
            .filter(|t| text.windows(t.len()).any(|w| w == t.as_slice()))
            .collect();
        let enough = found.len() >= 2 || found.iter().any(|t| t.len() >= 2);
        h.coverage = if enough {
            0.5 + 0.5 * found.len() as f32 / terms.len() as f32
        } else {
            0.0
        };
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbook_core::ids::{DocId, PageIx};

    #[test]
    fn keeps_two_syllable_words() {
        assert_eq!(keywords("Kỳ vọng là gì?"), ["ky", "ky vong", "vong"]);
        assert!(keywords("là gì thế?").is_empty());
    }

    #[test]
    fn window_follows_the_keywords() {
        let source = SourceRef {
            doc: DocId(1),
            page: PageIx(0),
            is_read: true,
        };
        let filler = "Câu này nói chuyện khác hẳn và khá dài. ".repeat(60);
        let page = PageText {
            source,
            text: format!("{filler}Entropy đo độ bất định. {filler}"),
        };
        let terms = weigh(&["entropy".into()], &[1], 10);
        let hit = best_window(page, &terms);
        assert!(hit.passage.text.contains("Entropy") && hit.passage.text.chars().count() <= WINDOW);
        assert_eq!(hit.coverage, 1.0);
    }

    struct One(&'static str);

    #[async_trait]
    impl PassageSource for One {
        async fn search(&self, _: &[String], _: Pages, _: usize) -> Result<Vec<PageText>, AiError> {
            let source = SourceRef {
                doc: DocId(1),
                page: PageIx(0),
                is_read: true,
            };
            Ok(vec![PageText {
                source,
                text: self.0.into(),
            }])
        }
        async fn frequency(&self, terms: &[String]) -> Result<(Vec<u32>, u32), AiError> {
            Ok((vec![1; terms.len()], 10))
        }
        async fn has_other_language(&self, _: &str) -> Result<bool, AiError> {
            Ok(true)
        }
    }

    #[test]
    fn one_common_word_is_not_enough_evidence() {
        let coverage = |text, terms: [&str; 2]| {
            let hits =
                futures::executor::block_on(hits_for_terms(&One(text), &terms.map(str::to_owned)))
                    .unwrap();
            assert_eq!(hits.len(), 1, "mỗi trang chỉ một đoạn");
            hits[0].coverage
        };
        assert_eq!(
            coverage("Our model of a car engine.", ["model", "uncertainty"]),
            0.0
        );
        assert!(coverage("Model uncertainty is large.", ["model", "uncertainty"]) >= 0.5);
        assert!(
            coverage(
                "The learning rate is too large.",
                ["learning rate", "tốc độ học"]
            ) >= 0.5
        );
    }
}
