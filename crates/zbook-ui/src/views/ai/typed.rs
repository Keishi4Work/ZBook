//! Câu hỏi tự gõ: ô hỏi, tìm đoạn trong project, và lời nhắc khi đoạn đó nằm ở trang chưa đọc (05 AI-03).

use super::card::{Card, Step};
use super::look;
use crate::actions::{MarkPages, SearchContent};
use crate::model::Models;
use crate::service::{DocStatus, Mark, PageMark};
use crate::strings as s;
use crate::theme::tokens::space;
use crate::theme::{IconName, StyledExt, theme};
use crate::ui::{Button, IconButton, field, link};
use crate::views::ai::CardEvent;
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, IntoElement, ParentElement, Styled,
    Subscription, Window, div, prelude::FluentBuilder, px,
};
use gpui_kit::component::input::{InputEvent, InputState};
use zbook_ai::backend::AiError;
use zbook_ai::tutor::{AskEvent, Opened};
use zbook_core::gate::{AskAnyway, ReadScope, SourceRef};
use zbook_core::guide;
use zbook_core::text::normalize::{Form, normalize_str};
use zbook_core::verify::is_question_filler;

/// Đoạn đang chọn dài hơn mức này thì chỉ nhắc lại phần đầu.
const ABOUT: usize = 140;
/// Số trang chưa đọc được kể ra.
const PAGES_SHOWN: usize = 3;

pub(super) struct Typed {
    input: Entity<InputState>,
    /// Câu đã gửi.
    pub asked: Option<String>,
    stage: Stage,
    /// Chỗ quay lại khi bấm bút chì rồi đổi ý.
    earlier: Option<Stage>,
    /// Cú bấm "Vẫn hỏi" hoặc "Viết phỏng đoán" chưa dùng tới.
    pass: Option<AskAnyway>,
    /// Các trang người học vừa nhận là đã học: chờ kho ghi xong rồi tìm lại.
    learned: Vec<SourceRef>,
    _events: [Subscription; 2],
}

#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Writing,
    /// Đang tìm, hoặc tìm hỏng.
    Searching,
    Unread(Vec<SourceRef>),
    Guessing(Vec<SourceRef>),
    NotFound,
    /// Có đoạn làm căn cứ. `also_unread` là trang chưa đọc cũng nói về điều này.
    Open {
        also_unread: Vec<SourceRef>,
    },
}

impl Typed {
    pub fn new(window: &mut Window, models: &Models, cx: &mut Context<Card>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(s::ASK_PROJECT));
        let enter = cx.subscribe_in(&input, window, |card, input, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) && !input.read(cx).is_composing() {
                card.ask_typed(window, cx);
            }
            cx.notify();
        });
        let marked = cx.observe_in(&models.library, window, |card, _, window, cx| {
            card.look_again(window, cx)
        });
        Self {
            input,
            asked: None,
            stage: Stage::Writing,
            earlier: None,
            pass: None,
            learned: Vec::new(),
            _events: [enter, marked],
        }
    }

    pub fn is_open(&self) -> bool {
        matches!(self.stage, Stage::Open { .. })
    }

    pub fn is_guessing(&self) -> bool {
        matches!(self.stage, Stage::Guessing(_))
    }
}

impl Card {
    /// Ô đang chờ người học gõ câu hỏi.
    pub fn question(&self) -> Option<&Entity<InputState>> {
        let typed = self.typed.as_ref()?;
        (typed.stage == Stage::Writing).then_some(&typed.input)
    }

    /// Có chữ chưa gửi, hoặc đang chờ AI.
    pub fn is_busy(&self, cx: &App) -> bool {
        let question = self.question().map(|q| q.read(cx).value());
        let sent = self.typed.as_ref().and_then(|t| t.asked.clone());
        let unsent =
            question.is_some_and(|q| !q.trim().is_empty() && Some(q.trim()) != sent.as_deref());
        unsent || !self.is_idle() || !self.words(cx).is_empty()
    }

    /// Có chữ người học gõ mà chưa gửi, hoặc đang chờ AI. Khác [`Self::is_busy`]: lời đã kiểm xong thì không tính.
    pub fn is_unfinished(&self, cx: &App) -> bool {
        let question = self.question().is_some() && self.is_busy(cx);
        question || !self.is_idle() || self.writing() && !self.words(cx).is_empty()
    }

    /// Chưa hỏi gì và cũng chưa gõ gì.
    pub fn is_blank(&self, cx: &App) -> bool {
        (self.typed.as_ref())
            .is_some_and(|t| t.asked.is_none() && t.input.read(cx).value().is_empty())
    }

    fn ask_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(typed) = self.typed.as_mut() else {
            return;
        };
        let question = typed.input.read(cx).value().trim().to_owned();
        if question.is_empty() || typed.stage != Stage::Writing {
            return;
        }
        typed.asked = Some(question);
        typed.earlier = None;
        typed.pass = None;
        if self.span.is_some() {
            // Người học đang ở ngay đoạn đó nên không qua cổng
            typed.stage = Stage::Open {
                also_unread: Vec::new(),
            };
            self.start_over(cx);
            self.run(Step::Ask(AskEvent::Start), window, cx);
        } else {
            self.find(None, window, cx);
        }
    }

    /// Tìm đoạn cho câu đang hỏi. `guess`: phỏng đoán đã viết trước khi đọc.
    pub(super) fn find(
        &mut self,
        guess: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(typed) = self.typed.as_mut() {
            typed.learned.clear();
            typed.stage = Stage::Searching;
        }
        if guess.is_none() {
            self.start_over(cx);
        }
        self.run(Step::Find { guess }, window, cx);
    }

    /// Đọc được mọi trang chỉ cho đúng câu này, và chỉ khi người học vừa bấm nút.
    pub(super) fn scope(&mut self) -> ReadScope {
        match self.typed.as_mut().and_then(|t| t.pass.take()) {
            Some(pass) => ReadScope::AllForThisQuestion(pass),
            None => ReadScope::ReadOnly,
        }
    }

    pub(super) fn found(
        &mut self,
        opened: Result<Opened, AiError>,
        guess: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(typed) = self.typed.as_mut() else {
            return;
        };
        let pages = |mut pages: Vec<SourceRef>| {
            pages.sort_by_key(|p| (p.doc, p.page));
            pages
        };
        match opened {
            Ok(Opened::Ready {
                session,
                also_unread,
                ..
            }) => {
                typed.stage = Stage::Open {
                    also_unread: pages(also_unread),
                };
                self.asking = Some(session);
                let first = guess.map_or(AskEvent::Start, AskEvent::Guess);
                self.run(Step::Ask(first), window, cx);
            }
            Ok(Opened::Unread(unread)) => {
                typed.stage = Stage::Unread(pages(unread));
                self.settle(window, cx);
            }
            Ok(Opened::NotFound) => {
                typed.stage = Stage::NotFound;
                self.settle(window, cx);
            }
            Err(error) => self.failed(error, window, cx),
        }
    }

    /// "Tôi đã học phần này rồi": các trang đó thành đã đọc, có Hoàn tác.
    fn learned(&mut self, pages: &[SourceRef], window: &mut Window, cx: &mut Context<Self>) {
        if let Some(typed) = self.typed.as_mut() {
            typed.learned = pages.to_vec();
        }
        let mark = |p: &SourceRef| Mark {
            doc: p.doc,
            pages: p.page.0..p.page.0 + 1,
            mark: PageMark::Read,
        };
        let said = s::learned(pages.len() as u32).into();
        let marks = pages.iter().map(mark).collect();
        (self.models).dispatch(MarkPages { marks, said }, window, cx);
    }

    fn look_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        let is_read = |p: &SourceRef| {
            let pdf = library.pdf(p.doc);
            pdf.is_some_and(|pdf| pdf.read.iter().any(|r| r.contains(&p.page.0)))
        };
        let ready = (self.typed.as_ref())
            .is_some_and(|t| !t.learned.is_empty() && t.learned.iter().all(is_read));
        if ready {
            self.find(None, window, cx);
        }
    }

    fn rephrase(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(typed) = self.typed.as_mut() {
            typed.earlier = Some(std::mem::replace(&mut typed.stage, Stage::Writing));
            typed.input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.set_selected_range(0..input.value().len(), cx);
            });
        }
        cx.notify();
    }

    /// Đang sửa câu hỏi mà đổi ý: về lại câu trả lời cũ.
    pub(super) fn keep_question(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(typed) = self.typed.as_mut() else {
            return false;
        };
        let Some(earlier) = typed.earlier.take() else {
            return false;
        };
        typed.stage = earlier;
        let asked = typed.asked.clone().unwrap_or_default();
        (typed.input).update(cx, |input, cx| input.set_value(asked, window, cx));
        self.enter(window, cx);
        cx.notify();
        true
    }

    /// Phần đầu thẻ: câu hỏi, và lời nhắc khi chưa có gì để dựa vào.
    pub(super) fn typed_part(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(typed) = &self.typed else {
            return Vec::new();
        };
        let secondary = theme(cx).text_secondary;
        let mut out = Vec::new();
        if typed.stage == Stage::Writing {
            if let Some(selected) = &self.selected {
                let about = div()
                    .v_stack()
                    .gap(px(space::S4))
                    .child(look::small(s::ABOUT_SELECTION, cx))
                    .child(look::quote(&shorten(&selected.term), cx));
                out.push(about.into_any_element());
            }
            let send = IconButton::new("send-question", IconName::ArrowUp, s::SEND)
                .small()
                .disabled(typed.input.read(cx).value().trim().is_empty())
                .on_click(cx.listener(|card, _, window, cx| card.ask_typed(window, cx)));
            let ask = div()
                .h_row()
                .gap(px(space::S4))
                .child(div().flex_1().min_w_0().child(field(
                    &typed.input,
                    s::ASK_PROJECT,
                    None,
                    window,
                    cx,
                )))
                .child(send);
            out.push(ask.into_any_element());
            return out;
        }
        let question = div()
            .flex()
            .gap(px(space::S8))
            .text_color(secondary)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(typed.asked.clone().unwrap_or_default()),
            )
            .when(self.is_idle(), |d| {
                d.child(
                    IconButton::new("edit-question", IconName::PenLine, s::EDIT_QUESTION)
                        .small()
                        .on_click(cx.listener(|card, _, window, cx| card.rephrase(window, cx))),
                )
            });
        out.push(question.into_any_element());
        match &typed.stage {
            Stage::Unread(pages) => {
                out.push(div().child(s::NOT_READ_YET).into_any_element());
                out.push(self.pages(pages, cx).into_any_element());
            }
            Stage::Guessing(_) => out.push(look::small(s::YOUR_GUESS, cx).into_any_element()),
            Stage::NotFound => {
                out.push(div().child(s::NOT_FOUND_TO_ASK).into_any_element());
                let waiting = pages_waiting(&self.models, cx);
                if waiting > 0 {
                    let note = div()
                        .text_color(secondary)
                        .child(s::not_searchable(waiting));
                    out.push(note.into_any_element());
                }
            }
            _ => {}
        }
        out
    }

    fn pages(&self, pages: &[SourceRef], cx: &mut Context<Self>) -> Div {
        let chips = pages.iter().take(PAGES_SHOWN).enumerate().map(|(i, page)| {
            let (view, page) = (cx.weak_entity(), *page);
            look::chip(("unread", i), self.place(page, cx), cx, move |_, cx| {
                let open = |_: &mut Self, cx: &mut Context<Self>| cx.emit(CardEvent::Open(page));
                view.update(cx, open).ok();
            })
            .into_any_element()
        });
        let chips: Vec<_> = chips.collect();
        div().flex().flex_wrap().gap(px(space::S4)).children(chips)
    }

    /// Nút của riêng câu tự gõ. `None`: các nút như khi hỏi về đoạn đang chọn.
    pub(super) fn typed_buttons(&self, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let typed = self.typed.as_ref()?;
        match &typed.stage {
            Stage::Unread(pages) => Some(self.gate(pages, cx)),
            Stage::NotFound => {
                let terms = search_terms(typed.asked.as_deref().unwrap_or_default());
                let find = (!terms.is_empty()).then(|| {
                    Button::new("search-instead", s::search_for(&terms))
                        .icon(IconName::Search)
                        .on_click(cx.listener(move |card, _, window, cx| {
                            card.models
                                .dispatch(SearchContent(terms.clone()), window, cx)
                        }))
                        .into_any_element()
                });
                Some(find.into_iter().collect())
            }
            Stage::Guessing(_) => {
                let skip = Button::new("skip-guess", s::SKIP_GUESS).ghost();
                let skip = skip.on_click(cx.listener(|card, _, window, cx| {
                    card.ask_anyway(AskAnyway::from_click(), window, cx)
                }));
                Some(vec![
                    self.send_button(s::SEND, cx).into_any_element(),
                    skip.into_any_element(),
                ])
            }
            Stage::Writing => Some(Vec::new()),
            _ => None,
        }
    }

    /// Ba nút ngang hàng: app nhắc chứ không chọn thay.
    fn gate(&self, pages: &[SourceRef], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let first = pages.first().copied();
        let open = first.map(|page| {
            Button::new("open-unread", s::open_page(page.page.display()))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(CardEvent::Open(page))))
                .into_any_element()
        });
        let guess = pages.to_vec();
        let guess = Button::new("write-guess", s::WRITE_GUESS).on_click(cx.listener(
            move |card, _, window, cx| {
                if let Some(typed) = card.typed.as_mut() {
                    typed.stage = Stage::Guessing(guess.clone());
                }
                card.start_over(cx);
                card.enter(window, cx);
            },
        ));
        let anyway = Button::new("ask-anyway", s::ASK_ANYWAY).on_click(
            cx.listener(|card, _, window, cx| card.ask_anyway(AskAnyway::from_click(), window, cx)),
        );
        open.into_iter()
            .chain([guess.into_any_element(), anyway.into_any_element()])
            .collect()
    }

    fn ask_anyway(&mut self, pass: AskAnyway, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(typed) = self.typed.as_mut() {
            typed.pass = Some(pass);
        }
        self.find(None, window, cx);
    }

    /// Gửi phỏng đoán: tính là một lần thử, nên được đọc trang chưa đọc cho câu này.
    pub(super) fn send_guess(
        &mut self,
        words: String,
        pass: AskAnyway,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(typed) = self.typed.as_mut() {
            typed.pass = Some(pass);
        }
        self.find(Some(words), window, cx);
    }

    /// Dưới cùng: liên kết nhỏ của lời nhắc, hoặc trang chưa đọc cũng nói về điều này.
    pub(super) fn typed_foot(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let typed = self.typed.as_ref().filter(|_| self.is_idle())?;
        match &typed.stage {
            Stage::Unread(pages) => {
                // Chỉ nhận là đã học những trang đang kể ra ở trên
                let shown = pages.iter().take(PAGES_SHOWN).copied().collect::<Vec<_>>();
                let (view, pages) = (cx.entity(), shown);
                let learned = link("learned", s::I_LEARNED_THIS, cx, move |_, window, cx| {
                    view.update(cx, |card, cx| card.learned(&pages, window, cx))
                });
                Some(learned.into_any_element())
            }
            Stage::Open { also_unread }
                if !also_unread.is_empty() && self.turn_of_guide() == guide::Turn::Point =>
            {
                let line = s::also_unread(also_unread[0].page.display());
                let foot = div()
                    .v_stack()
                    .gap(px(space::S8))
                    .child(look::line(cx))
                    .child(div().text_color(theme(cx).text_secondary).child(line))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(space::S8))
                            .children(self.gate(also_unread, cx)),
                    );
                Some(foot.into_any_element())
            }
            _ => None,
        }
    }
}

fn shorten(term: &str) -> String {
    let mut chars = term.chars();
    let mut short: String = chars.by_ref().take(ABOUT).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    short
}

/// Các từ mang nội dung trong câu hỏi, để tìm bằng ô tìm thường.
fn search_terms(question: &str) -> String {
    let words = question
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()));
    words
        .filter(|w| !w.is_empty() && !is_question_filler(&normalize_str(w, Form::Fold)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Số trang trong project còn chờ nhận dạng chữ.
fn pages_waiting(models: &Models, cx: &App) -> u32 {
    let project = models.library.read(cx).current.iter();
    let pdfs = project.flat_map(|p| p.pdfs.iter());
    pdfs.map(|pdf| match pdf.status {
        DocStatus::Ocr { done, total } => total.saturating_sub(done),
        _ => 0,
    })
    .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searching_instead_keeps_only_the_words_that_matter() {
        assert_eq!(search_terms("Martingale là gì?"), "Martingale");
        assert_eq!(search_terms("là gì?"), "");
        assert_eq!(shorten("ngắn"), "ngắn");
        assert_eq!(shorten(&"a".repeat(ABOUT + 5)).chars().count(), ABOUT + 1);
    }
}
