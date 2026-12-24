//! Cổng đọc: đoạn ở trang chưa đọc không tới được model trước khi người học bấm "Vẫn hỏi".

use std::ops::Range;

use crate::ids::{DocId, PageIx};
use crate::verify::split_sentences;

/// Tối đa số đoạn đưa vào một câu hỏi.
pub const MAX_PASSAGES: usize = 3;
/// Điểm phủ từ khóa tối thiểu để một đoạn đủ làm căn cứ.
pub const ENOUGH: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SourceRef {
    pub doc: DocId,
    pub page: PageIx,
    pub is_read: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    pub source: SourceRef,
    pub text: String,
}

/// Một đoạn tìm được, kèm điểm phủ từ khóa 0 đến 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub passage: Passage,
    pub coverage: f32,
}

/// Dấu vết của một cú bấm. Không `Clone`: mỗi lần bấm chỉ mở cổng cho đúng một câu hỏi.
#[derive(Debug)]
pub struct AskAnyway(());

impl AskAnyway {
    /// Chỉ gọi từ hàm xử lý nút "Vẫn hỏi" và "Viết phỏng đoán".
    pub fn from_click() -> Self {
        Self(())
    }
}

#[derive(Debug)]
pub enum ReadScope {
    ReadOnly,
    AllForThisQuestion(AskAnyway),
}

pub struct SentenceRef<'a> {
    pub text: &'a str,
    pub source: SourceRef,
}

/// Các đoạn được phép tới model. Chỉ tạo được bằng [`select`] hoặc [`PassageSet::from_selection`].
#[derive(Clone, Debug, PartialEq)]
pub struct PassageSet {
    passages: Vec<Passage>,
    sentences: Vec<(usize, Range<usize>)>,
}

impl PassageSet {
    fn new(passages: Vec<Passage>) -> Self {
        let sentences = passages
            .iter()
            .enumerate()
            .flat_map(|(i, p)| split_sentences(&p.text).into_iter().map(move |r| (i, r)))
            .collect();
        Self {
            passages,
            sentences,
        }
    }

    /// Đoạn người học đang ở đó: không qua cổng (`05` AI-03).
    pub fn from_selection(passage: Passage) -> Self {
        Self::new(vec![passage])
    }

    /// Như [`Self::from_selection`], khi vùng bôi đen nằm trên nhiều trang: mỗi trang một đoạn.
    pub fn from_selections(passages: Vec<Passage>) -> Self {
        Self::new(passages)
    }

    pub fn passages(&self) -> &[Passage] {
        &self.passages
    }

    /// Mọi câu theo thứ tự; câu thứ n là `s<n>`.
    pub fn sentences(&self) -> impl Iterator<Item = SentenceRef<'_>> {
        self.sentences.iter().map(|(i, r)| {
            let p = &self.passages[*i];
            SentenceRef {
                text: &p.text[r.clone()],
                source: p.source,
            }
        })
    }

    pub fn len(&self) -> usize {
        self.sentences.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sentences.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    /// `also_unread`: trang chưa đọc cũng nói về điều này, chỉ để nhắc.
    Open {
        passages: PassageSet,
        also_unread: Vec<SourceRef>,
    },
    Unread(Vec<SourceRef>),
    NotFound,
}

pub fn select(hits: Vec<Hit>, scope: ReadScope) -> Decision {
    let mut good: Vec<Hit> = hits.into_iter().filter(|h| h.coverage >= ENOUGH).collect();
    good.sort_by(|a, b| b.coverage.total_cmp(&a.coverage));
    let pages = |hits: &[Hit]| {
        let mut out: Vec<SourceRef> = Vec::new();
        for h in hits.iter().filter(|h| !h.passage.source.is_read) {
            if !out.contains(&h.passage.source) {
                out.push(h.passage.source);
            }
        }
        out
    };
    let (open, also_unread) = match scope {
        ReadScope::AllForThisQuestion(_) => (good, Vec::new()),
        ReadScope::ReadOnly => {
            let unread = pages(&good);
            (
                good.into_iter()
                    .filter(|h| h.passage.source.is_read)
                    .collect(),
                unread,
            )
        }
    };
    let set = PassageSet::new(
        open.into_iter()
            .take(MAX_PASSAGES)
            .map(|h| h.passage)
            .collect(),
    );
    match (set.is_empty(), also_unread.is_empty()) {
        (false, _) => Decision::Open {
            passages: set,
            also_unread,
        },
        (true, false) => Decision::Unread(also_unread),
        (true, true) => Decision::NotFound,
    }
}

/// Phạm vi tóm tắt dài nhất, khoảng 5 đoạn trích.
pub const SUMMARY_CHARS: usize = 6_000;

/// Cổng cho Tóm tắt: người học chỉ định trang nên không xét điểm phủ. `None` khi phần được phép
/// đọc dài quá sức chứa của model.
pub fn for_summary(pages: Vec<Passage>, scope: ReadScope) -> Option<Decision> {
    let (open, unread): (Vec<Passage>, Vec<Passage>) = match scope {
        ReadScope::AllForThisQuestion(_) => (pages, Vec::new()),
        ReadScope::ReadOnly => pages.into_iter().partition(|p| p.source.is_read),
    };
    let also_unread: Vec<SourceRef> = unread.iter().map(|p| p.source).collect();
    if open.iter().map(|p| p.text.chars().count()).sum::<usize>() > SUMMARY_CHARS {
        return None;
    }
    let passages = PassageSet::new(open);
    Some(match (passages.is_empty(), also_unread.is_empty()) {
        (false, _) => Decision::Open {
            passages,
            also_unread,
        },
        (true, false) => Decision::Unread(also_unread),
        (true, true) => Decision::NotFound,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;

    pub(crate) fn passage(page: u32, is_read: bool, text: &str) -> Passage {
        Passage {
            source: SourceRef {
                doc: DocId(1),
                page: PageIx(page),
                is_read,
            },
            text: text.into(),
        }
    }
    pub(crate) fn set(text: &str) -> PassageSet {
        PassageSet::from_selection(passage(0, true, text))
    }
    fn hit(page: u32, is_read: bool, coverage: f32) -> Hit {
        Hit {
            passage: passage(page, is_read, "Một câu."),
            coverage,
        }
    }

    #[test]
    fn four_cells_of_the_table() {
        assert!(
            matches!(select(vec![hit(1, true, 0.9)], ReadScope::ReadOnly), Decision::Open { also_unread, .. } if also_unread.is_empty())
        );
        assert!(
            matches!(select(vec![hit(1, false, 0.9)], ReadScope::ReadOnly), Decision::Unread(p) if p.len() == 1)
        );
        assert!(
            matches!(select(vec![hit(1, true, 0.6), hit(2, false, 0.9)], ReadScope::ReadOnly), Decision::Open { also_unread, .. } if also_unread.len() == 1)
        );
        assert_eq!(
            select(vec![hit(1, true, 0.1)], ReadScope::ReadOnly),
            Decision::NotFound
        );
        let anyway = ReadScope::AllForThisQuestion(AskAnyway::from_click());
        assert!(matches!(
            select(vec![hit(1, false, 0.9)], anyway),
            Decision::Open { .. }
        ));
    }

    proptest! {
        /// N12: chưa bấm "Vẫn hỏi" thì không câu nào của trang chưa đọc lọt vào.
        #[test]
        fn unread_never_reaches_the_model(hits in prop::collection::vec((0u32..9, any::<bool>(), 0f32..1.0), 0..12)) {
            let hits = hits.into_iter().map(|(p, r, c)| hit(p, r, c)).collect();
            if let Decision::Open { passages, .. } = select(hits, ReadScope::ReadOnly) {
                prop_assert!(passages.sentences().all(|s| s.source.is_read));
                prop_assert!(passages.passages().len() <= MAX_PASSAGES);
            }
        }
    }
}
