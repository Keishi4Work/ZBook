//! Câu hỏi tự gõ: ô hỏi, tìm đoạn trong project, và lời nhắc khi đoạn đó nằm ở trang chưa đọc (05 AI-03).

use super::card::{Card, Step};
use super::look;
use crate::actions::{MarkPages, SearchContent};
use crate::ai::{AiService, Section, Selected};
use crate::model::Models;
use crate::service::{DocStatus, Mark, PageMark};
use crate::strings as s;
use crate::theme::tokens::space;
use crate::theme::{IconName, StyledExt, theme};
use crate::ui::{Button, IconButton, field, link};
use crate::views::ai::CardEvent;
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, IntoElement, ParentElement, Styled,
    Subscription, Task, Window, div, prelude::FluentBuilder, px,
};
use gpui_kit::component::input::{InputEvent, InputState};
use std::ops::Range;
use std::rc::Rc;
use zbook_ai::backend::AiError;
use zbook_ai::tutor::{AskEvent, Opened, Outcome, SummaryTarget, TurnEvent, asks_for_summary};
use zbook_core::PageIx;
use zbook_core::anchor::TextPos;
use zbook_core::gate::{AskAnyway, ReadScope, SourceRef};
use zbook_core::guide;
use zbook_core::text::normalize::{Form, normalize_str};
use zbook_core::verify::is_question_filler;

/// Đoạn đang chọn dài hơn mức này thì chỉ nhắc lại phần đầu.
const ABOUT: usize = 140;
/// Số trang chưa đọc được kể ra.
const PAGES_SHOWN: usize = 3;

/// Chỗ đang đọc: trang, và phần của trang nằm trên chỗ đó.
pub type Here = Rc<dyn Fn(&App) -> (PageIx, f32)>;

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
    here: Here,
    /// Câu đang hỏi là nhờ tóm tắt.
    summary: Option<Summary>,
    _events: [Subscription; 2],
}

/// Lần nhờ tóm tắt: lúc gửi đang đọc tới đâu, và phần sách tìm được.
struct Summary {
    here: (PageIx, f32),
    part: Option<(Option<String>, Range<u32>)>,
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
    pub fn new(here: Here, window: &mut Window, models: &Models, cx: &mut Context<Card>) -> Self {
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
            here,
            summary: None,
            _events: [enter, marked],
        }
    }

    pub fn is_open(&self) -> bool {
        matches!(self.stage, Stage::Open { .. })
    }

    pub fn is_guessing(&self) -> bool {
        matches!(self.stage, Stage::Guessing(_))
    }

    pub fn is_summary(&self) -> bool {
        self.summary.is_some()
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
    pub fn is_unfinished(&self, window: &Window, cx: &App) -> bool {
        let question = self.question().is_some() && self.is_busy(cx);
        let writing = self.writing() && !self.words(cx).is_empty();
        question || writing || !self.is_idle() || self.has_reason(window, cx)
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
        typed.earlier = None;
        typed.pass = None;
        let here = asks_for_summary(&question).then(|| (typed.here)(cx));
        typed.summary = here.map(|here| Summary { here, part: None });
        typed.asked = Some(question);
        let hint = match typed.is_summary() {
            true => s::WRITE_MAIN_IDEA,
            false => s::TRY_ANSWER,
        };
        (self.input()).update(cx, |input, cx| input.set_placeholder(hint, window, cx));
        if self.typed.as_ref().is_some_and(Typed::is_summary) {
            self.start_over(cx);
            self.sum_up(false, window, cx);
        } else if self.has_passage() {
            // Người học đang ở ngay đoạn đó nên không qua cổng
            if let Some(typed) = self.typed.as_mut() {
                typed.stage = Stage::Open {
                    also_unread: Vec::new(),
                };
            }
            self.start_over(cx);
            self.run(Step::Ask(AskEvent::Start), window, cx);
        } else {
            self.find(None, window, cx);
        }
    }

    pub(super) fn is_summary(&self) -> bool {
        self.typed.as_ref().is_some_and(Typed::is_summary)
    }

    /// Dàn ý đang hiện, chờ người học viết ý chính.
    pub(super) fn has_outline(&self) -> bool {
        let outline = |l: &TurnEvent| matches!(l, TurnEvent::Outline(_));
        self.is_summary()
            && self.typed.as_ref().is_some_and(Typed::is_open)
            && self.turn().outcome == Some(Outcome::Answered)
            && self.turn().lines.iter().any(outline)
    }

    /// Lần đầu chỉ đưa dàn ý. `again`: người học đã viết ý chính, hoặc vẫn muốn bản tóm tắt.
    pub(super) fn sum_up(&mut self, again: bool, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.words(cx);
        // Ý chính đã gửi ở lần trước thì đi theo: ô viết lúc này trống
        let idea = match words.is_empty() {
            false => Some(words),
            true => self.turn().said.clone(),
        };
        let idea = idea.filter(|_| again);
        if let Some(typed) = self.typed.as_mut() {
            typed.learned.clear();
            typed.stage = Stage::Open {
                also_unread: Vec::new(),
            };
        }
        self.run(Step::Summary { again, idea }, window, cx);
    }

    /// Lấy chữ của phần cần tóm tắt rồi đưa cho `Tutor`.
    pub(super) fn read_section(
        &mut self,
        again: bool,
        service: &dyn AiService,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (tutor, scope) = (service.tutor(), self.scope());
        let Some(typed) = self.typed.as_ref() else {
            return;
        };
        let Some(summary) = &typed.summary else {
            return;
        };
        let of_passage = |(start, end): (TextPos, TextPos), selected: &Selected| Section {
            title: None,
            pages: start.page.0..end.page.0 + 1,
            target: SummaryTarget {
                outline: Vec::new(),
                pages: selected.passages.passages().to_vec(),
            },
        };
        let section = match (self.span, self.gone) {
            (Some(span), _) => {
                let selected = service.selected(self.doc(), span, cx);
                cx.background_spawn(async move { Ok(of_passage(span, &selected.await?)) })
            }
            // Đoạn không còn trong bản mới: chữ đã đọc từ bản cũ vẫn là đoạn người học hỏi
            (None, Some(span)) => match &self.selected {
                Some(selected) => Task::ready(Ok(of_passage(span, selected))),
                None => return self.give_up(s::PASSAGE_MISSING, window, cx),
            },
            (None, None) => {
                let question = typed.asked.clone().unwrap_or_default();
                service.section(self.doc(), summary.here, question, cx)
            }
        };
        self.follow(window, cx, async move |this, cx| {
            let section = section.await;
            let start = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                let section = match section {
                    Ok(section) => section,
                    Err(error) => {
                        eprintln!("zbook: không đọc được phần cần tóm tắt: {error:#}");
                        this.give_up(s::AI_FAILED, window, cx);
                        return None;
                    }
                };
                if let Some(typed) = this.typed.as_mut()
                    && let Some(summary) = typed.summary.as_mut()
                {
                    summary.part = Some((section.title, section.pages));
                }
                let target = section.target;
                if target.pages.is_empty() && (again || target.outline.is_empty()) {
                    this.give_up(s::NO_TEXT_HERE, window, cx);
                    return None;
                }
                if again {
                    let anyway = matches!(scope, ReadScope::AllForThisQuestion(_));
                    let pages = target.pages.iter().map(|p| p.source);
                    let sent = pages.filter(|p| anyway || p.is_read).collect();
                    this.sends(sent);
                }
                Some(tutor.summarize(target, scope, again))
            };
            this.update_in(cx, start).ok().flatten()
        });
    }

    /// Phần cần tóm tắt toàn trang chưa đọc.
    pub(super) fn not_read(&mut self) {
        let mut pages: Vec<_> = self.left_out().to_vec();
        pages.sort_by_key(|p| (p.doc, p.page));
        if let Some(typed) = self.typed.as_mut() {
            typed.stage = Stage::Unread(pages);
        }
    }

    /// Các trang của phần cần tóm tắt mà AI không được đọc.
    fn left_out(&self) -> &[SourceRef] {
        let unread = |l: &'_ TurnEvent| matches!(l, TurnEvent::AlsoUnread(_));
        match self.turn().lines.iter().find(|l| unread(l)) {
            Some(TurnEvent::AlsoUnread(pages)) => pages,
            _ => &[],
        }
    }

    /// Hỏi lại cùng câu đó, khi vừa được phép đọc thêm trang.
    fn ask_same(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_summary() {
            self.sum_up(true, window, cx);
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
                passages,
                ..
            }) => {
                typed.stage = Stage::Open {
                    also_unread: pages(also_unread),
                };
                (self.asking, self.opened) = (Some(session), Some(passages));
                let first = guess.map_or(AskEvent::Start, AskEvent::Guess);
                self.run(Step::Ask(first), window, cx);
            }
            Ok(Opened::Unread(unread)) => {
                self.log("gated", cx);
                let Some(typed) = self.typed.as_mut() else {
                    return;
                };
                typed.stage = Stage::Unread(pages(unread));
                self.settle(window, cx);
            }
            Ok(Opened::NotFound) => {
                typed.stage = Stage::NotFound;
                self.log("not_found", cx);
                self.settle(window, cx);
            }
            Err(error) => {
                self.log("error", cx);
                self.failed(error, window, cx)
            }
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
            self.ask_same(window, cx);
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
        out.extend(self.part(cx));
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
        let guess = (!self.is_summary()).then(|| {
            Button::new("write-guess", s::WRITE_GUESS)
                .on_click(cx.listener(move |card, _, window, cx| {
                    if let Some(typed) = card.typed.as_mut() {
                        typed.stage = Stage::Guessing(guess.clone());
                    }
                    card.start_over(cx);
                    card.enter(window, cx);
                }))
                .into_any_element()
        });
        let anyway = self.anyway_button(cx).into_any_element();
        open.into_iter().chain(guess).chain([anyway]).collect()
    }

    fn anyway_button(&self, cx: &mut Context<Self>) -> Button {
        let label = match self.is_summary() {
            true => s::SUM_UP_ANYWAY,
            false => s::ASK_ANYWAY,
        };
        Button::new("ask-anyway", label).on_click(
            cx.listener(|card, _, window, cx| card.ask_anyway(AskAnyway::from_click(), window, cx)),
        )
    }

    /// Nút khi câu hỏi là nhờ tóm tắt. `None`: chưa có gì để làm tiếp ngoài hỏi lại.
    pub(super) fn summary_buttons(&self, cx: &mut Context<Self>) -> Option<Vec<Button>> {
        if self.has_outline() {
            // Đang bôi đen một đoạn thì người học ở ngay đó, không qua cổng
            let here = self.has_passage();
            let anyway = Button::new("sum-up", s::SUM_UP_ANYWAY).ghost();
            let anyway = anyway.on_click(cx.listener(move |card, _, window, cx| match here {
                true => card.ask_anyway(AskAnyway::from_click(), window, cx),
                false => card.sum_up(true, window, cx),
            }));
            return Some(vec![self.send_button(s::SEND, cx), anyway]);
        }
        let too_long = self.turn().outcome == Some(Outcome::TooLong);
        if self.turn().explains() || too_long && self.turn().said.is_some() {
            let said = self.turn().said.clone();
            let label = said.as_ref().map_or(s::REWRITE, |_| s::SAVE_MY_WORDS);
            let to_note = Button::new("rewrite", label).icon(IconName::PenLine);
            return Some(vec![to_note.on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(CardEvent::ToNote(said.clone().unwrap_or_default()))
            }))]);
        }
        (!self.turn().is_empty()).then(Vec::new)
    }

    /// Gửi ý chính của phần này: bản tóm tắt hiện dưới lời đó để tự so.
    pub(super) fn send_idea(
        &mut self,
        pass: AskAnyway,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.has_passage() {
            true => self.ask_anyway(pass, window, cx),
            false => self.sum_up(true, window, cx),
        }
    }

    /// Phần sách đang nói tới, ngay dưới câu hỏi.
    fn part(&self, cx: &App) -> Option<AnyElement> {
        let summary = self.typed.as_ref()?.summary.as_ref();
        let (title, pages) = summary.filter(|_| !self.has_passage())?.part.as_ref()?;
        let line = s::part(title.as_deref(), pages);
        let line = div().text_color(theme(cx).text_secondary).child(line);
        Some(line.into_any_element())
    }

    /// Dưới dàn ý: mời viết ý chính, hoặc vì sao chỉ có dàn ý.
    pub(super) fn under_outline(&self) -> Option<AnyElement> {
        let line = div();
        let line = match self.turn().outcome {
            Some(Outcome::TooLong) => line.child(s::TOO_LONG_TO_SUM_UP),
            _ if self.has_outline() && self.is_idle() => line.medium().child(s::MAIN_IDEA),
            _ => return None,
        };
        Some(line.into_any_element())
    }

    fn ask_anyway(&mut self, pass: AskAnyway, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(typed) = self.typed.as_mut() {
            typed.pass = Some(pass);
        }
        self.ask_same(window, cx);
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
            Stage::Open { .. } if self.turn().explains() && !self.left_out().is_empty() => {
                let foot = div()
                    .v_stack()
                    .items_start()
                    .gap(px(space::S8))
                    .child(look::line(cx).w_full())
                    .child(
                        div()
                            .text_color(theme(cx).text_secondary)
                            .child(s::left_out(self.left_out().len() as u32)),
                    )
                    .child(self.anyway_button(cx));
                Some(foot.into_any_element())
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
