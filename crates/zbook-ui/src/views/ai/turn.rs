//! Những gì một lượt đã nói, dựng từ luồng sự kiện của `Tutor`.

use serde_json::{Value, json};
use std::ops::Range;
use zbook_ai::tutor::{ClaimResult, Outcome, OutlineItem, Status, TurnEvent};
use zbook_core::verdict::{Headline, Label};
use zbook_core::verify::Cited;
use zbook_core::{DocId, PageIx};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Turn {
    /// Lời người học gửi ở lượt này.
    pub said: Option<String>,
    pub lines: Vec<TurnEvent>,
    pub status: Option<Status>,
    /// `None`: chưa xong.
    pub outcome: Option<Outcome>,
}

/// Kiểm tra ý hiểu: kết luận, từng ý theo thứ tự người học viết, phần còn thiếu, câu nối ý. Hỏi: theo thứ tự tới.
fn rank(event: &TurnEvent) -> (u8, usize) {
    match event {
        TurnEvent::Headline(_) => (0, 0),
        TurnEvent::Claim(ClaimResult { span, .. })
        | TurnEvent::Rechecking(span)
        | TurnEvent::Beside { span, .. } => (1, span.start),
        TurnEvent::Missing(_) => (2, 0),
        TurnEvent::LinkQuestion(_) => (3, 0),
        TurnEvent::AlsoUnread(_) => (4, 0),
        _ => (1, 0),
    }
}

/// Một ý, hoặc kết luận: tới sau thì thay bản trước.
fn replaces(new: &TurnEvent, old: &TurnEvent) -> bool {
    use TurnEvent::{Claim, Headline, Rechecking};
    match (new, old) {
        (Headline(_), Headline(_)) => true,
        (Claim(_) | Rechecking(_), Claim(_) | Rechecking(_)) => rank(new) == rank(old),
        _ => false,
    }
}

impl Turn {
    pub fn new(said: Option<String>) -> Self {
        Self {
            said,
            ..Self::default()
        }
    }

    /// Lượt nối tiếp trên cùng nội dung: đọc lại một ý, hay về lại ô viết.
    pub fn again(&self) -> Self {
        Self {
            status: None,
            outcome: None,
            ..self.clone()
        }
    }

    pub fn push(&mut self, event: TurnEvent) {
        match event {
            TurnEvent::Status(status) => self.status = Some(status),
            TurnEvent::Done(outcome) => (self.status, self.outcome) = (None, Some(outcome)),
            event => {
                self.lines.retain(|old| !replaces(&event, old));
                let at = self.lines.partition_point(|l| rank(l) <= rank(&event));
                self.lines.insert(at, event);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// AI vừa nói một điều về nội dung, không chỉ gợi ý hay hỏi lại.
    pub fn explains(&self) -> bool {
        let told = |l: &TurnEvent| matches!(l, TurnEvent::Sentence { .. } | TurnEvent::General(_));
        self.lines.iter().any(told)
    }

    /// Mọi câu gốc đang hiện trong thẻ.
    /// Chỗ đáng trích nhất trong file này: câu gốc đầu tiên, không thì tên mục đầu tiên của dàn ý.
    pub fn first_quote(&self, doc: DocId) -> Option<(PageIx, String)> {
        let sources = self.sources();
        let cited = (sources.iter()).map(|c| (*c.source(), c.text().to_owned()));
        let outline = self.lines.iter().find_map(|l| match l {
            TurnEvent::Outline(items) => items.first(),
            _ => None,
        });
        let title = outline.map(|item| (item.source, item.title.clone()));
        let mut all = cited.chain(title);
        all.find(|(at, _)| at.doc == doc)
            .map(|(at, quote)| (at.page, quote))
    }

    pub fn sources(&self) -> Vec<&Cited> {
        let mut out: Vec<&Cited> = Vec::new();
        for line in &self.lines {
            let cited: Vec<&Cited> = match line {
                TurnEvent::Quote(source)
                | TurnEvent::Sentence { source, .. }
                | TurnEvent::Beside { source, .. } => vec![source],
                TurnEvent::OnTrack(r) | TurnEvent::OffTrack(r) => vec![&r.source],
                TurnEvent::Claim(claim) => claim.source.iter().collect(),
                TurnEvent::Missing(sources) => sources.iter().collect(),
                _ => Vec::new(),
            };
            for source in cited {
                if !out.contains(&source) {
                    out.push(source);
                }
            }
        }
        out
    }

    pub fn claims(&self) -> impl Iterator<Item = &ClaimResult> {
        self.lines.iter().filter_map(|l| match l {
            TurnEvent::Claim(claim) => Some(claim),
            _ => None,
        })
    }

    pub fn headline(&self) -> Option<Headline> {
        self.lines.iter().find_map(|l| match l {
            TurnEvent::Headline(line) => Some(*line),
            _ => None,
        })
    }

    /// Nhận xét từng ý, để giữ cùng lần diễn đạt. `None`: người học tự so, không có nhận xét nào.
    pub fn result(&self) -> Option<Value> {
        self.headline()?;
        let said = self.said.as_deref().unwrap_or_default();
        let claims = self.claims().map(|c| {
            json!({
                "said": said.get(c.span.clone()),
                "label": c.label.code(),
                "source": c.source.as_ref().map(Cited::text),
                "wrong": c.wrong.clone().and_then(|w| said.get(w)),
                "why": c.why.as_ref().map(|w| w.text()),
            })
        });
        let missing = self.lines.iter().flat_map(|l| match l {
            TurnEvent::Missing(sources) => sources.as_slice(),
            _ => &[],
        });
        Some(json!({
            "claims": claims.collect::<Vec<_>>(),
            "missing": missing.map(Cited::text).collect::<Vec<_>>(),
        }))
    }

    /// Những gì người học đã thấy, cho nhật ký. Đáp án của model không có trong [`TurnEvent`] nên không lọt vào đây.
    pub fn record(&self) -> Value {
        let source = |c: &Cited| json!({ "page": c.source().page.0, "quote": c.text() });
        let said = |span: &Range<usize>| self.said.as_ref().and_then(|said| said.get(span.clone()));
        let lines = self.lines.iter().filter_map(|line| {
            Some(match line {
                TurnEvent::Quote(c) => json!({ "quote": source(c) }),
                TurnEvent::OnTrack(r) => {
                    json!({ "on_track": r.why.text(), "source": source(&r.source) })
                }
                TurnEvent::OffTrack(r) => {
                    json!({ "off_track": r.why.text(), "source": source(&r.source) })
                }
                TurnEvent::Hint(text) => json!({ "hint": text.text() }),
                TurnEvent::Question(text) => json!({ "question": text.text() }),
                TurnEvent::Step(text) => json!({ "step": text.text() }),
                TurnEvent::Sentence { source: c, text } => {
                    json!({ "sentence": text.text(), "source": source(c) })
                }
                TurnEvent::General(text) => json!({ "general": text.text() }),
                TurnEvent::Outline(items) => {
                    let item =
                        |i: &OutlineItem| json!({ "title": i.title, "page": i.source.page.0 });
                    json!({ "outline": items.iter().map(item).collect::<Vec<_>>() })
                }
                TurnEvent::Claim(c) => json!({
                    "said": said(&c.span),
                    "label": c.label.code(),
                    "source": c.source.as_ref().map(source),
                    "wrong": c.wrong.as_ref().and_then(said),
                    "why": c.why.as_ref().map(|w| w.text()),
                }),
                TurnEvent::Missing(sources) => {
                    json!({ "missing": sources.iter().map(source).collect::<Vec<_>>() })
                }
                TurnEvent::Beside { span, source: c } => {
                    json!({ "said": said(span), "source": source(c) })
                }
                TurnEvent::Headline(line) => json!({ "headline": line.code() }),
                TurnEvent::LinkQuestion(text) => json!({ "link_question": text.text() }),
                TurnEvent::AlsoUnread(pages) => {
                    json!({ "also_unread": pages.iter().map(|p| p.page.0).collect::<Vec<_>>() })
                }
                TurnEvent::Rechecking(_) | TurnEvent::Status(_) | TurnEvent::Done(_) => {
                    return None;
                }
            })
        });
        Value::Array(lines.collect())
    }

    /// Phần cần chọn sẵn khi bấm "Sửa và kiểm lại": cụm lệch đầu tiên.
    pub fn first_wrong(&self) -> Option<Range<usize>> {
        self.wrong().into_iter().next()
    }

    /// Mọi cụm lệch. Model không chỉ ra được cụm nào thì là cả ý.
    pub fn wrong(&self) -> Vec<Range<usize>> {
        let off = self.claims().filter(|c| c.label == Label::Conflict);
        off.map(|c| c.wrong.clone().unwrap_or(c.span.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(at: usize, label: Label) -> TurnEvent {
        TurnEvent::Claim(ClaimResult {
            span: at..at + 5,
            label,
            source: None,
            why: None,
            wrong: (label == Label::Conflict).then_some(at + 1..at + 3),
        })
    }

    #[test]
    fn claims_follow_the_learner_and_settle_once() {
        let mut turn = Turn::new(Some("aaaaa bbbbb ccccc".into()));
        turn.push(claim(6, Label::Conflict));
        turn.push(TurnEvent::Rechecking(0..5));
        turn.push(TurnEvent::Missing(vec![]));
        turn.push(TurnEvent::Status(Status::Coverage));
        turn.push(claim(12, Label::Unsure));
        turn.push(claim(0, Label::Match));
        let spans: Vec<_> = turn.claims().map(|c| c.span.start).collect();
        assert_eq!(spans, [0, 6, 12]);
        assert_eq!(turn.lines.len(), 4, "ý đang kiểm lại đã được thay");
        assert_eq!(turn.first_wrong(), Some(7..9));
        assert_eq!(turn.status, Some(Status::Coverage));
        turn.push(TurnEvent::Done(Outcome::Answered));
        assert_eq!((turn.status, turn.outcome.is_some()), (None, true));
        let mut again = turn.again();
        again.push(claim(6, Label::Match));
        assert_eq!((again.claims().count(), again.first_wrong()), (3, None));
        assert_eq!(again.outcome, None);
    }
}
