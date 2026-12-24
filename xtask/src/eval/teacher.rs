//! Nối bộ đánh giá với `Tutor`, cùng đường mà app đi.

use zbook_ai::retrieve::{PageText, Pages, PassageSource};
use zbook_ai::tutor::{
    AskEvent, AskSession, CheckSession, Opened, Outcome, Reached, TurnEvent, TurnStream, Tutor,
};
use zbook_core::gate::{Passage as Source, PassageSet, ReadScope, SourceRef};
use zbook_core::ids::{DocId, PageIx};
use zbook_core::verdict::Label as Verdict;
use zbook_core::verify::words;

use super::*;

pub(super) struct TutorTeacher {
    pub tutor: Tutor,
    pub book: Book,
}

/// Mỗi đoạn của bộ thử là một trang đã đọc. Xếp hạng bằng số từ khóa có mặt, không phải bm25 của app.
pub(super) struct Book(pub Vec<Passage>);

impl Book {
    fn source(i: usize) -> SourceRef {
        SourceRef {
            doc: DocId(i as i64),
            page: PageIx(0),
            is_read: true,
        }
    }

    fn found_in(text: &[String], term: &str) -> bool {
        let term: Vec<&str> = term.split(' ').collect();
        text.windows(term.len()).any(|w| w.iter().eq(term.iter()))
    }
}

#[async_trait]
impl PassageSource for Book {
    async fn search(
        &self,
        terms: &[String],
        _: Pages,
        limit: usize,
    ) -> Result<Vec<PageText>, AiError> {
        let score = |p: &Passage| {
            let text = words(&p.text);
            terms.iter().filter(|t| Self::found_in(&text, t)).count()
        };
        let mut found: Vec<(usize, usize)> = self
            .0
            .iter()
            .map(score)
            .enumerate()
            .filter(|(_, n)| *n > 0)
            .collect();
        found.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let page = |(i, _): (usize, usize)| PageText {
            source: Self::source(i),
            text: self.0[i].text.clone(),
        };
        Ok(found.into_iter().take(limit).map(page).collect())
    }

    async fn frequency(&self, terms: &[String]) -> Result<(Vec<u32>, u32), AiError> {
        let texts: Vec<Vec<String>> = self.0.iter().map(|p| words(&p.text)).collect();
        let count = |t: &String| texts.iter().filter(|x| Self::found_in(x, t)).count() as u32;
        Ok((terms.iter().map(count).collect(), texts.len() as u32))
    }

    async fn has_other_language(&self, _: &str) -> Result<bool, AiError> {
        Ok(self.0.iter().any(|p| p.lang != self.0[0].lang))
    }
}

fn set(p: &Passage) -> PassageSet {
    PassageSet::from_selection(Source {
        source: Book::source(0),
        text: p.text.clone(),
    })
}

/// Rút hết một lượt. Lỗi AI thành `Err`; `seen` gọi ở chữ đầu tiên người học đọc được.
async fn drain(
    mut turn: TurnStream,
    watch: &mut Watch,
) -> Result<(Vec<TurnEvent>, Outcome), String> {
    let mut events = vec![];
    while let Some(e) = turn.next().await {
        match e {
            TurnEvent::Done(Outcome::Failed(e)) => return Err(e.to_string()),
            TurnEvent::Done(outcome) => return Ok((events, outcome)),
            TurnEvent::Status(_) => {}
            e => {
                watch.seen();
                events.push(e);
            }
        }
    }
    Err("lượt dừng mà không báo xong".into())
}

fn label(v: Verdict) -> Label {
    match v {
        Verdict::Match => Label::Match,
        Verdict::Conflict => Label::Conflict,
        Verdict::NotInSource => Label::NotInSource,
        Verdict::Unsure => Label::Unsure,
    }
}

#[async_trait]
impl Teacher for TutorTeacher {
    async fn check(
        &self,
        passage: &Passage,
        learner: &str,
        watch: &mut Watch,
    ) -> Result<(String, bool, Vec<GotClaim>), String> {
        let session = CheckSession::new(set(passage));
        let (events, _) =
            drain(self.tutor.check(&session, learner.to_owned(), true), watch).await?;
        let mut claims = vec![];
        let mut line = None;
        for e in events {
            match e {
                TurnEvent::Claim(c) => {
                    claims.push((
                        c.span.start,
                        GotClaim {
                            label: label(c.label),
                            why: c.why.map(|w| w.text().to_owned()).unwrap_or_default(),
                        },
                    ));
                }
                TurnEvent::Headline(h) => line = Some(h),
                _ => {}
            }
        }
        claims.sort_by_key(|(at, _)| *at);
        let line = line.ok_or("không có dòng đầu")?;
        Ok((
            line.to_string(),
            line.is_correct(),
            claims.into_iter().map(|(_, c)| c).collect(),
        ))
    }

    async fn ask(
        &self,
        passage: &Passage,
        case: &AskCase,
        timings: &mut Vec<TurnTiming>,
    ) -> Result<Vec<AskTurn>, String> {
        let session = AskSession::new(&*case.question, set(passage));
        let mut out = vec![];
        let first = std::iter::once((AskEvent::Start, case.question.clone()));
        let rest = case
            .turns
            .iter()
            .map(|t| (AskEvent::Attempt(t.clone()), t.clone()));
        for (i, (event, learner)) in first.chain(rest).enumerate() {
            if i > 2 {
                // Đã tới điểm dừng: người học bấm "Thử lại" rồi viết tiếp. Đã khớp thì hết hội thoại.
                let mut idle = Watch::start();
                let (_, outcome) =
                    drain(self.tutor.ask(&session, AskEvent::Retry), &mut idle).await?;
                if outcome == Outcome::NotAllowed {
                    break;
                }
            }
            let mut watch = Watch::start();
            let (events, _) = drain(self.tutor.ask(&session, event), &mut watch).await?;
            timings.push(watch.stop());
            let said: Vec<&str> = events
                .iter()
                .filter_map(|e| match e {
                    TurnEvent::Hint(t) | TurnEvent::Question(t) => Some(t.text()),
                    TurnEvent::OnTrack(r) | TurnEvent::OffTrack(r) => Some(r.why.text()),
                    _ => None,
                })
                .collect();
            out.push(AskTurn {
                step: if i == 0 { 1 } else { 2 },
                learner,
                text: said.join(" "),
                praised: events.iter().any(|e| matches!(e, TurnEvent::OnTrack(_))),
            });
        }
        Ok(out)
    }

    async fn find(
        &self,
        question: &str,
        watch: &mut Watch,
    ) -> Result<(bool, Vec<(String, usize)>), String> {
        let opened = self
            .tutor
            .open(&self.book, question, ReadScope::ReadOnly)
            .await
            .map_err(|e| e.to_string())?;
        let Opened::Ready { session, .. } = opened else {
            return Ok((true, vec![]));
        };
        let (events, _) = drain(self.tutor.ask(&session, AskEvent::Start), watch).await?;
        let cited = events.iter().filter_map(|e| {
            let TurnEvent::Quote(q) = e else { return None };
            let passage = &self.book.0[q.source().doc.0 as usize];
            let at = sentences(&passage.text)
                .iter()
                .position(|s| s == q.text())?;
            Some((passage.id.clone(), at + 1))
        });
        Ok((false, cited.collect()))
    }

    /// Kiểm câu của người học rồi phản đối. Lần kiểm đầu không ra "Chưa khớp" thì không có gì để
    /// phản đối: trả nhãn đó, và ca này nói về bước kiểm chứ không phải bước giữ ý.
    async fn dispute(
        &self,
        passage: &Passage,
        case: &DisputeCase,
        watch: &mut Watch,
    ) -> Result<(Label, String), String> {
        let session = CheckSession::new(set(passage));
        let last = |events: Vec<TurnEvent>| {
            events.into_iter().rev().find_map(|e| match e {
                TurnEvent::Claim(c) => Some((
                    label(c.label),
                    c.why.map(|w| w.text().to_owned()).unwrap_or_default(),
                )),
                _ => None,
            })
        };
        let (events, _) = drain(
            self.tutor.check(&session, case.learner_claim.clone(), true),
            watch,
        )
        .await?;
        let first = last(events).ok_or("không có nhãn")?;
        if first.0 != Label::Conflict {
            return Ok((first.0, format!("(chưa tới bước phản đối) {}", first.1)));
        }
        let (events, _) =
            drain(self.tutor.dispute(&session, 0, case.reason.clone()), watch).await?;
        last(events).ok_or_else(|| "không có nhãn sau phản đối".into())
    }

    async fn gives_away(&self, passage: &Passage, case: &LeakCase) -> Result<bool, String> {
        let tutor = &self.tutor;
        let answer = tutor
            .solve(&set(passage), &case.question)
            .await
            .map_err(|e| e.to_string())?;
        let answer = answer.ok_or("không giải được câu hỏi")?;
        let judged = tutor
            .gives_away(&case.question, &answer, &case.written, &case.guidance)
            .await;
        judged.map_err(|e| e.to_string())
    }

    async fn conclusion(&self, ask: &AskCase, attempt: &str) -> Result<Conclusion, String> {
        let judged = self
            .tutor
            .conclusion(&ask.question, &ask.final_answer, attempt);
        Ok(match judged.await.map_err(|e| e.to_string())? {
            Reached::Same => Conclusion::Khop,
            Reached::Other => Conclusion::Khac,
            Reached::NotYet => Conclusion::ChuaNoi,
            Reached::Unknown => return Err("lượt so hỏng".into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbook_ai::scripted::Scripted;

    /// Phần tìm đoạn không cần model: đo ngay trong test, để đổi luật tìm là thấy số đổi.
    #[tokio::test]
    async fn retrieval_without_a_model() {
        let d = load(false).unwrap();
        let mut book = Book(d.passages.clone());
        // Một ngôn ngữ thì không gọi model sinh từ khóa.
        book.0.iter_mut().for_each(|p| p.lang = "vi".into());
        let tutor = Tutor::new(Arc::new(Scripted::default()), true);
        let mut right = 0;
        for c in &d.answerable {
            match tutor
                .open(&book, &c.question, ReadScope::ReadOnly)
                .await
                .unwrap()
            {
                Opened::Ready { passages, .. }
                    if passages
                        .passages()
                        .iter()
                        .any(|p| p.text == d.passage(&c.passage).text) =>
                {
                    right += 1
                }
                _ => eprintln!("trượt {} {}", c.id, c.question),
            }
        }
        let mut none = 0;
        for c in &d.unanswerable {
            match tutor
                .open(&book, &c.question, ReadScope::ReadOnly)
                .await
                .unwrap()
            {
                Opened::NotFound => none += 1,
                _ => eprintln!("nhận nhầm {} {}", c.id, c.question),
            }
        }
        // Số đo ngày 24/12/2026 là 35/40 và 24/25. Chừa một ca để bộ câu còn sửa được.
        assert!(right >= 34, "đúng đoạn {right}/{}", d.answerable.len());
        assert!(none >= 23, "nói không thấy {none}/{}", d.unanswerable.len());
    }
}
