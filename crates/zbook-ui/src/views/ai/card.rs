//! Một thẻ neo vào một đoạn. Thẻ giữ phiên hỏi, chữ người học đang viết và lượt đang hiện; lượt nào được
//! làm gì tiếp do `zbook_core::guide` quyết định.

use super::look::{self, Verdict};
use super::turn::Turn;
use super::typed::{Here, Typed};
use crate::actions::{
    Cancel, LIST, ListConfirm, ListDown, ListUp, MarkStuck, SetStuck, ShowError, keys,
};
use crate::ai::{AiService, AiState, Loading, Selected, TurnLog};
use crate::model::Models;
use crate::model::ai::Ai;
use crate::service::{Attempt, StuckMark};
use crate::strings as s;
use crate::theme::tokens::{font, radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::{MenuEntry, MenuItem, Shut, float, menu_list};
use crate::ui::{Button, IconButton, Tone, field, icon, progress, spinner, tag};
use futures::StreamExt;
use gpui::{
    AnyElement, App, AppContext, AsyncWindowContext, ClickEvent, ClipboardItem, Context, Div,
    Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Task,
    WeakEntity, Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use std::ops::Range;
use std::time::Instant;
use uuid::Uuid;
use zbook_ai::backend::AiError;
use zbook_ai::model::{default_model, find};
use zbook_ai::tutor::{
    AskEvent, AskSession, CheckSession, ClaimResult, Outcome, OutlineItem, Remark, Status,
    TurnEvent, TurnStream, Tutor,
};
use zbook_core::anchor::{PageLink, TextPos, ai_block};
use zbook_core::gate::{AskAnyway, PassageSet, SourceRef};
use zbook_core::guide::{self, ExplainButton, Stop};
use zbook_core::text::normalize::{Form, normalize_str};
use zbook_core::verdict::{Headline, Label};
use zbook_core::verify::Cited;
use zbook_core::{DocId, NoteId};

/// Ngữ cảnh phím của khối kiểm tra trong ghi chú.
pub const CHECK_BLOCK: &str = "CheckBlock";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ask,
    Check,
    Define,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => s::ASK,
            Self::Check => s::CHECK,
            Self::Define => s::DEFINE,
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Self::Ask => IconName::MessagesSquare,
            Self::Check => IconName::MessageSquareCheck,
            Self::Define => IconName::BookA,
        }
    }
}

#[derive(Clone, Debug)]
pub enum CardEvent {
    /// Thu thành chấm ở lề.
    Fold,
    /// Trích đoạn này sang ghi chú, kèm lời của người học nếu có.
    ToNote(String),
    /// Làm câu này sáng lên trên trang.
    Show(Cited),
    /// Mở một trang chưa đọc: thẻ thu lại, nhường chỗ cho việc đọc.
    Open(SourceRef),
    /// Tới một trang trong dàn ý, thẻ vẫn mở.
    Go(SourceRef),
    /// Bấm chuột vào thẻ: pane chứa nó thành pane đang dùng, như khi bấm vào chỗ khác trong pane.
    Pressed,
    /// Bàn phím về lại ghi chú, khối vẫn mở.
    Leave,
    /// Sửa đoạn văn trong ghi chú; khoảng là cụm lệch, tính trong lời đã kiểm.
    Fix(Option<Range<usize>>),
}

/// Khối nằm trong ghi chú, ngay dưới đoạn văn: lời của người học là chính đoạn đó, không có ô viết.
struct InNote {
    id: NoteId,
    words: String,
    /// Đủ rộng để đặt lời của người học cạnh câu gốc.
    wide: bool,
}

#[derive(Clone, Debug)]
pub(super) enum Step {
    /// Tìm đoạn cho câu tự gõ, rồi hỏi luôn.
    Find {
        guess: Option<String>,
    },
    Ask(AskEvent),
    Check {
        /// Người học bấm "Vẫn kiểm tra" dù câu gần giống nguyên văn.
        anyway: bool,
    },
    Dispute {
        at: usize,
    },
    Define,
    Summary {
        /// `false`: chỉ đưa dàn ý, không cần model.
        again: bool,
        /// Ý chính người học vừa viết.
        idea: Option<String>,
    },
}

impl Step {
    /// Thao tác và nút đã mở lượt này, như ghi trong nhật ký.
    fn names(&self) -> (&'static str, &'static str) {
        match self {
            Self::Find { guess: None } | Self::Ask(AskEvent::Start) => ("ask", "start"),
            Self::Find { guess: Some(_) } | Self::Ask(AskEvent::Guess(_)) => ("ask", "guess"),
            Self::Ask(AskEvent::Attempt(_)) => ("ask", "attempt"),
            Self::Ask(AskEvent::MoreHint) => ("ask", "more_hint"),
            Self::Ask(AskEvent::ExplainStep) => ("ask", "explain"),
            Self::Ask(AskEvent::NextStep) => ("ask", "next_step"),
            Self::Ask(AskEvent::Retry) => ("ask", "retry"),
            Self::Check { anyway: false } => ("check", "start"),
            Self::Check { anyway: true } => ("check", "anyway"),
            Self::Dispute { .. } => ("dispute", "start"),
            Self::Define => ("define", "start"),
            Self::Summary { again: false, .. } => ("summary", "start"),
            Self::Summary { again: true, .. } => ("summary", "again"),
        }
    }
}

/// Cho nhật ký: các lượt của một câu hỏi, và lượt đang chạy.
struct Session {
    id: Uuid,
    /// Số lượt đã chạy, để biết một việc chậm xong là của lượt nào.
    runs: u32,
    logged: u32,
    started: Instant,
    /// Các trang lượt này gửi cho model.
    sent: Vec<SourceRef>,
    /// Lần diễn đạt đã lưu trong lượt này.
    attempt: Option<i64>,
}

impl Session {
    fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            runs: 0,
            logged: 0,
            started: Instant::now(),
            sent: Vec::new(),
            attempt: None,
        }
    }
}

/// Vì sao lượt vừa rồi không có gì để hiện.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trouble {
    Stopped,
    Copied,
    Other(&'static str),
}

/// Các đoạn còn vướng của PDF mà thẻ đang nói tới, để menu biết là đánh dấu hay bỏ dấu.
#[derive(Default)]
struct Stuck {
    /// PDF nào, và [`Library::passages_version`](crate::model::library::Library::passages_version) lúc đọc.
    of: Option<(DocId, u64)>,
    list: Vec<StuckMark>,
    loading: Option<Task<()>>,
}

/// Mục trong menu "…".
#[derive(Clone, Copy, PartialEq, Eq)]
enum More {
    Explain,
    SaveWords,
    /// Lời giải nghĩa hoặc giải thích của AI.
    CopyWords,
    CopyQuote,
    /// Đánh dấu còn vướng, hoặc bỏ dấu.
    Stuck,
}

pub struct Card {
    kind: Kind,
    doc: DocId,
    note: Option<InNote>,
    /// `None`: câu tự gõ, không về đoạn nào; hoặc đoạn đã mất, xem `gone`.
    pub(super) span: Option<(TextPos, TextPos)>,
    /// Chỗ cũ của đoạn, khi bản mới của file không còn nó.
    pub(super) gone: Option<(TextPos, TextPos)>,
    pub(super) typed: Option<Typed>,
    pub(super) models: Models,
    focus: FocusHandle,
    pub(super) selected: Option<Selected>,
    pub(super) asking: Option<AskSession>,
    /// Các đoạn tìm được cho câu tự gõ, làm căn cứ của `asking`.
    pub(super) opened: Option<PassageSet>,
    checking: Option<CheckSession>,
    turn: Turn,
    /// Lượt trước lượt đang chạy: trả lại khi dừng hoặc hỏng.
    before: Option<Turn>,
    /// Bỏ đi là hủy lượt.
    running: Option<Task<()>>,
    last: Option<Step>,
    /// Việc đang chờ AI dùng được.
    waiting: Option<Step>,
    trouble: Option<Trouble>,
    input: Entity<TextareaState>,
    /// Đang sửa lời đã kiểm.
    editing: bool,
    /// Lời ở lần kiểm trước đó, để biết câu nào vừa được kiểm lại.
    earlier: Option<String>,
    /// Ý đang bị phản đối, tính bằng chỗ bắt đầu của nó.
    disputing: Option<usize>,
    reason: Entity<InputState>,
    /// Ý mà lý do trong ô `reason` đang nói tới, chưa đọc lại xong.
    reason_for: Option<usize>,
    /// Lần diễn đạt vừa lưu: lần kiểm sau nối vào nó.
    attempt: Option<i64>,
    session: Session,
    stuck: Stuck,
    /// Xin giải thích lúc đang viết dở: ô viết vẫn hiện, chữ đó đi theo sang ghi chú.
    drafting: bool,
    /// Dòng đang sáng trong menu "…".
    menu: Option<usize>,
    menu_focus: FocusHandle,
    menu_shut: Shut,
    ready: bool,
    _events: Vec<Subscription>,
}

impl EventEmitter<CardEvent> for Card {}

impl Focusable for Card {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Card {
    /// Hỏi về đoạn `span`.
    pub fn new(
        kind: Kind,
        doc: DocId,
        span: (TextPos, TextPos),
        models: Models,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::blank(kind, doc, Some(span), models, window, cx);
        match kind {
            Kind::Ask => this.run(Step::Ask(AskEvent::Start), window, cx),
            Kind::Define => this.run(Step::Define, window, cx),
            Kind::Check => this.read_selected(cx),
        }
        this
    }

    /// Câu hỏi tự gõ. `span`: đoạn đang chọn lúc mở, câu hỏi là về đoạn đó.
    pub fn typed(
        doc: DocId,
        span: Option<(TextPos, TextPos)>,
        here: Here,
        models: Models,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let typed = Typed::new(here, window, &models, cx);
        let mut this = Self::blank(Kind::Ask, doc, span, models, window, cx);
        this.typed = Some(typed);
        this.read_selected(cx);
        this
    }

    /// Kiểm tra đoạn vừa viết trong ghi chú với đoạn trích ở trên nó.
    pub fn in_note(
        (doc, span): (DocId, (TextPos, TextPos)),
        (id, words): (NoteId, String),
        models: Models,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::blank(Kind::Check, doc, Some(span), models, window, cx);
        let wide = false;
        this.note = Some(InNote { id, words, wide });
        this.run(Step::Check { anyway: false }, window, cx);
        this
    }

    /// Đoạn văn trong ghi chú vừa đổi.
    pub fn set_words(&mut self, words: &str, cx: &mut Context<Self>) {
        if let Some(note) = self.note.as_mut().filter(|n| n.words != words) {
            note.words = words.to_owned();
            cx.notify();
        }
    }

    /// Bề rộng của khối trong ghi chú, chỉ biết khi đang xếp chỗ.
    pub fn set_width(&mut self, width: f32) {
        if let Some(note) = &mut self.note {
            note.wide = width >= metrics::CHECK_WIDE;
        }
    }

    /// Kiểm tra đoạn văn trong ghi chú. Đã kiểm đúng những chữ này thì thôi.
    pub fn check_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn.outcome.is_none() || self.is_editing() {
            self.send(window, cx);
        }
    }

    /// Các chỗ lệch, tính trong đoạn văn. `None`: đoạn văn đã khác lời được kiểm.
    pub fn wrong_words(&self) -> Option<Vec<Range<usize>>> {
        let words = self.note.as_ref().map(|n| &*n.words);
        (self.turn.said.as_deref() == words).then(|| self.turn.wrong())
    }

    /// Đọc trước đoạn đang chọn, khi lượt đầu còn chờ người học gõ.
    fn read_selected(&self, cx: &mut Context<Self>) {
        let Some((service, span)) = self.models.ai.read(cx).service().zip(self.span) else {
            return;
        };
        let selected = service.selected(self.doc, span, cx);
        cx.spawn(async move |this, cx| {
            let selected = selected.await;
            this.update(cx, |this, cx| {
                // Đọc hỏng thì lượt hỏi sẽ đọc lại và báo
                this.selected = this.selected.take().or(selected.ok());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn blank(
        kind: Kind,
        doc: DocId,
        span: Option<(TextPos, TextPos)>,
        models: Models,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let state = TextareaState::new(window, cx);
            match kind {
                Kind::Check => state.placeholder(s::OWN_WORDS).auto_grow(3, 8),
                _ => (state.placeholder(s::TRY_ANSWER).auto_grow(2, 6)).submit_on_enter(true),
            }
        });
        let reason = cx.new(|cx| InputState::new(window, cx).placeholder(s::WHY_DISAGREE));
        let events = vec![
            cx.subscribe_in(&input, window, |this, input, event, window, cx| {
                if let InputEvent::PressEnter { secondary, shift } = event {
                    let sends = match this.kind {
                        Kind::Check => *secondary,
                        _ => !*shift,
                    };
                    // Bộ gõ còn đang ghép dấu thì Enter là của bộ gõ
                    if sends && !input.read(cx).is_composing() {
                        this.send(window, cx);
                    }
                }
                cx.notify();
            }),
            cx.subscribe_in(&reason, window, |this, reason, event, window, cx| {
                if let (InputEvent::PressEnter { .. }, Some(at)) = (event, this.disputing)
                    && !reason.read(cx).is_composing()
                {
                    this.run(Step::Dispute { at }, window, cx);
                }
                cx.notify();
            }),
            cx.observe_in(&models.ai, window, |this, _, window, cx| {
                let ready = this.models.ai.read(cx).info().state.can_ask();
                let was = std::mem::replace(&mut this.ready, ready);
                if ready
                    && !was
                    && let Some(step) = this.waiting.take()
                {
                    this.run(step, window, cx);
                }
                cx.notify();
            }),
            cx.observe(&models.library, |this, _, cx| this.load_stuck(cx)),
        ];
        Self {
            kind,
            doc,
            note: None,
            span,
            gone: None,
            typed: None,
            ready: models.ai.read(cx).info().state.can_ask(),
            models,
            focus: cx.focus_handle(),
            selected: None,
            asking: None,
            opened: None,
            checking: None,
            turn: Turn::default(),
            before: None,
            running: None,
            last: None,
            waiting: None,
            trouble: None,
            input,
            editing: false,
            earlier: None,
            disputing: None,
            reason,
            reason_for: None,
            attempt: None,
            session: Session::new(),
            stuck: Stuck::default(),
            drafting: false,
            menu: None,
            menu_focus: cx.focus_handle(),
            menu_shut: Shut::default(),
            _events: events,
        }
    }

    /// Đoạn này đã dời chỗ trong file. `None`: chưa thấy nó trong chữ hiện tại.
    pub fn move_to(&mut self, span: Option<(TextPos, TextPos)>, cx: &mut Context<Self>) {
        self.gone = match span {
            None => self.span.or(self.gone),
            Some(_) => None,
        };
        self.span = span;
        cx.notify();
    }

    /// Thẻ nói về một đoạn đã chọn, dù đoạn đó còn thấy trong file hay không.
    pub(super) fn has_passage(&self) -> bool {
        self.span.is_some() || self.gone.is_some()
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub(super) fn doc(&self) -> DocId {
        self.doc
    }

    pub fn turn(&self) -> &Turn {
        &self.turn
    }

    /// Ô viết của người học.
    pub fn input(&self) -> &Entity<TextareaState> {
        &self.input
    }

    /// Đang gõ lý do không đồng ý: chỗ duy nhất gõ được trong khối của ghi chú. Khối biến mất lúc này thì phần
    /// còn lại của câu rơi vào ghi chú.
    pub fn is_disputing(&self) -> bool {
        self.disputing.is_some()
    }

    pub fn types_reason(&self, window: &Window, cx: &App) -> bool {
        self.is_disputing() && self.reason.focus_handle(cx).is_focused(window)
    }

    /// Có lý do gõ dở, hoặc đang gõ nó.
    pub fn has_reason(&self, window: &Window, cx: &App) -> bool {
        let blank = self.reason.read(cx).value().trim().is_empty();
        self.is_disputing() && (!blank || self.types_reason(window, cx))
    }

    /// Không còn gì để gõ trong thẻ: thẻ cạnh trang sách giữ bàn phím để Esc thu nó, khối trong ghi chú thì trả lại.
    fn rest(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.note {
            Some(_) => cx.emit(CardEvent::Leave),
            None => window.focus(&self.focus, cx),
        }
    }

    /// Bàn phím vào ô viết nếu đang có, không thì vào thẻ.
    pub fn enter(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_disputing() {
            self.reason
                .update(cx, |reason, cx| reason.focus(window, cx));
        } else if let Some(question) = self.question() {
            question.update(cx, |question, cx| question.focus(window, cx));
        } else if self.writing() {
            self.input.update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.rest(window, cx);
        }
    }

    pub(super) fn words(&self, cx: &App) -> String {
        match &self.note {
            Some(note) => note.words.clone(),
            None => self.input.read(cx).value().trim().to_owned(),
        }
    }

    /// Đang sửa lời đã kiểm: kết quả cũ còn hiện, nút thành "Kiểm lại".
    fn is_editing(&self) -> bool {
        let checked = self
            .turn
            .said
            .as_deref()
            .filter(|_| self.turn.outcome.is_some());
        let changed = |n: &InNote| checked.is_some_and(|said| said != n.words);
        self.editing || self.note.as_ref().is_some_and(changed)
    }

    pub(super) fn turn_of_guide(&self) -> guide::Turn {
        (self.asking.as_ref()).map_or(guide::Turn::New, AskSession::turn)
    }

    pub(super) fn is_idle(&self) -> bool {
        self.running.is_none() && self.waiting.is_none()
    }

    /// Có ô viết không.
    pub(super) fn writing(&self) -> bool {
        self.is_idle()
            && self.note.is_none()
            && match self.kind {
                Kind::Ask if self.typed.as_ref().is_some_and(|t| !t.is_open()) => {
                    self.typed.as_ref().is_some_and(Typed::is_guessing)
                }
                Kind::Ask if self.is_summary() => self.has_outline(),
                Kind::Ask => match self.turn_of_guide() {
                    guide::Turn::Point | guide::Turn::Respond => true,
                    guide::Turn::Explain => self.drafting,
                    _ => false,
                },
                Kind::Check => self.turn.outcome.is_none() || self.editing,
                Kind::Define => false,
            }
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.words(cx);
        let ready = self.writing() || self.note.is_some() && self.is_idle();
        if words.is_empty() || !ready {
            return;
        }
        if self.typed.as_ref().is_some_and(Typed::is_guessing) {
            return self.send_guess(words, AskAnyway::from_click(), window, cx);
        }
        if self.is_summary() {
            return self.send_idea(AskAnyway::from_click(), window, cx);
        }
        let step = match self.kind {
            // Đang được giải thích thì không còn lượt thử nào để gửi
            Kind::Ask if self.drafting => return,
            Kind::Ask => Step::Ask(AskEvent::Attempt(words)),
            Kind::Check => Step::Check { anyway: false },
            Kind::Define => return,
        };
        self.run(step, window, cx);
    }

    /// Câu hỏi mới: bỏ các lượt của câu trước. Chữ chưa gửi trong ô viết thì giữ.
    pub(super) fn start_over(&mut self, cx: &mut Context<Self>) {
        (self.asking, self.opened) = (None, None);
        (self.before, self.trouble) = (None, None);
        self.session = Session::new();
        self.turn = Turn::default();
        cx.notify();
    }

    pub(super) fn run(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        (self.menu, self.trouble, self.disputing) = (None, None, None);
        cx.notify();
        let ai = self.models.ai.read(cx);
        // Dàn ý lấy thẳng từ sách
        let free = matches!(step, Step::Summary { again: false, .. });
        let Some(service) = (ai.service()).filter(|_| free || ai.info().state.can_ask()) else {
            self.waiting = Some(step);
            return;
        };
        self.waiting = None;
        self.last = Some(step.clone());
        self.session.runs += 1;
        self.session.started = Instant::now();
        (self.session.attempt, self.session.sent) = (None, Vec::new());
        let explains = matches!(step, Step::Ask(AskEvent::ExplainStep | AskEvent::NextStep));
        self.drafting = explains && !self.words(cx).is_empty();
        let turn = match &step {
            Step::Ask(AskEvent::Attempt(words) | AskEvent::Guess(words)) => {
                Turn::new(Some(words.clone()))
            }
            Step::Check { .. } => Turn::new(Some(self.words(cx))),
            Step::Summary { idea, .. } => Turn::new(idea.clone()),
            Step::Dispute { .. } | Step::Ask(AskEvent::Retry) => self.turn.again(),
            _ => Turn::default(),
        };
        let shown = std::mem::replace(&mut self.turn, turn);
        // Lượt trước còn dở thì bản cần trả lại vẫn là bản đã giữ
        if shown.outcome.is_some() {
            self.before = Some(shown);
        }
        if let Step::Find { guess } = step {
            return self.search(guess, &*service, window, cx);
        }
        if let Step::Summary { again, .. } = step {
            return self.read_section(again, &*service, window, cx);
        }
        let missing = self.span.filter(|_| self.selected.is_none());
        let selected = missing.map(|span| service.selected(self.doc, span, cx));
        self.follow(window, cx, async move |this, cx| {
            let selected = match selected {
                Some(selected) => selected.await.map(Some),
                None => Ok(None),
            };
            let start = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                match selected {
                    Ok(Some(selected)) => this.selected = Some(selected),
                    Ok(None) => {}
                    Err(error) => {
                        eprintln!("zbook: không đọc được đoạn đang chọn: {error:#}");
                        this.stop_with(Trouble::Other(s::AI_FAILED), window, cx);
                        return None;
                    }
                }
                if matches!(step, Step::Check { .. }) && this.is_cut() {
                    this.stop_with(Trouble::Stopped, window, cx);
                    return None;
                }
                let stream = this.start(step, &service.tutor(), cx);
                if stream.is_none() {
                    this.stop_with(Trouble::Other(s::NO_TEXT_HERE), window, cx);
                }
                stream
            };
            this.update_in(cx, start).ok().flatten()
        });
    }

    /// Chạy một lượt: `open` đọc những gì cần rồi mở luồng trả lời, `None` là đã tự báo.
    pub(super) fn follow(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        open: impl AsyncFnOnce(&WeakEntity<Self>, &mut AsyncWindowContext) -> Option<TurnStream>
        + 'static,
    ) {
        self.running = Some(cx.spawn_in(window, async move |this, cx| {
            let Some(mut stream) = open(&this, cx).await else {
                return;
            };
            while let Some(event) = stream.next().await {
                let hear = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.hear(event, window, cx)
                };
                if this.update_in(cx, hear).is_err() {
                    return;
                }
            }
        }));
        if self.focus.contains_focused(window, cx) {
            // Ô viết vừa biến mất. Chưa trả bàn phím cho ghi chú: Enter bấm thừa một lần sẽ rơi vào đó
            window.focus(&self.focus, cx);
        }
    }

    fn search(
        &mut self,
        guess: Option<String>,
        service: &dyn AiService,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.models.library.read(cx).project_id() else {
            return;
        };
        let question = (self.typed.as_ref()).and_then(|t| t.asked.clone());
        let question = question.unwrap_or_default();
        let (tutor, library) = (service.tutor(), service.library(project));
        let scope = self.scope();
        // Chấm điểm vài chục trang mất vài chục mili giây, nên không làm ở luồng giao diện
        let opened = (cx.background_executor())
            .spawn(async move { tutor.open(&*library, &question, scope).await });
        self.running = Some(cx.spawn_in(window, async move |this, cx| {
            let opened = opened.await;
            this.update_in(cx, |this, window, cx| this.found(opened, guess, window, cx))
                .ok();
        }));
        if self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
    }

    /// `None`: không có chữ nào để dựa vào.
    fn start(&mut self, step: Step, tutor: &Tutor, cx: &App) -> Option<TurnStream> {
        let selected = (self.selected.as_ref()).filter(|s| !s.passages.is_empty());
        let exact = selected.map(|s| s.exact.clone());
        let sent = match (&step, self.asking.as_ref().and(self.opened.as_ref())) {
            (Step::Ask(_), Some(opened)) => Some(opened),
            (Step::Check { .. } | Step::Dispute { .. }, _) => exact.as_ref(),
            _ => selected.map(|s| &s.passages),
        };
        self.session.sent = sent.map(pages_of).unwrap_or_default();
        Some(match step {
            Step::Ask(event) => {
                if self.asking.is_none() {
                    let typed = (self.typed.as_ref()).and_then(|t| t.asked.clone());
                    let question = typed.unwrap_or(s::stuck_on(&selected?.term));
                    self.asking = Some(AskSession::new(question, selected?.passages.clone()));
                }
                tutor.ask(self.asking.as_ref()?, event)
            }
            Step::Define => tutor.define(selected?.passages.clone(), selected?.term.clone()),
            Step::Check { anyway } => {
                let session = &*self.checking.get_or_insert(CheckSession::new(exact?));
                let words = self.turn.said.clone().unwrap_or_default();
                tutor.check(session, words, anyway)
            }
            Step::Dispute { at } => {
                let session = &*self.checking.get_or_insert(CheckSession::new(exact?));
                let reason = self.reason.read(cx).value().to_string();
                tutor.dispute(session, at, reason)
            }
            Step::Find { .. } | Step::Summary { .. } => return None,
        })
    }

    fn hear(&mut self, event: TurnEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let TurnEvent::Done(outcome) = event else {
            let judged = matches!(event, TurnEvent::Headline(_));
            self.turn.push(event);
            // Kết luận tới sau mọi ý. Câu nối ý còn đang viết mà thẻ đóng thì lời đã kiểm vẫn phải được giữ
            if judged {
                self.save_attempt(window, cx);
            }
            return;
        };
        let last = self.last.clone();
        self.log_outcome(&outcome, cx);
        match outcome {
            Outcome::Failed(error) => self.failed(error, window, cx),
            Outcome::Unsure => {
                self.stop_with(Trouble::Other(s::AI_UNSURE), window, cx);
            }
            Outcome::Copied => {
                self.stop_with(Trouble::Copied, window, cx);
            }
            Outcome::NotAllowed | Outcome::Superseded => {
                if matches!(last, Some(Step::Summary { .. })) {
                    self.not_read();
                }
                self.stop_with(Trouble::Stopped, window, cx);
                self.trouble = None;
            }
            done => {
                self.running = None;
                let before = self.before.take();
                // Người học tự so: không có kết luận, mà vẫn là đã diễn đạt (05 mục 4.6)
                let compared = done == Outcome::SideBySide;
                match last {
                    Some(
                        Step::Ask(AskEvent::Attempt(_) | AskEvent::Guess(_))
                        | Step::Summary { again: true, .. },
                    ) => {
                        self.clear_words(window, cx);
                    }
                    Some(Step::Check { .. }) => self.earlier = before.and_then(|t| t.said),
                    Some(Step::Dispute { .. }) => self.reason_for = None,
                    _ => {}
                }
                self.editing = false;
                self.turn.push(TurnEvent::Done(done));
                if compared {
                    self.save_attempt(window, cx);
                }
                self.keep_focus(window, cx);
            }
        }
    }

    pub(super) fn sends(&mut self, pages: Vec<SourceRef>) {
        self.session.sent = pages;
    }

    fn log_outcome(&mut self, outcome: &Outcome, cx: &App) {
        if matches!(outcome, Outcome::TooLong | Outcome::NotAllowed) {
            // Bị chặn trước khi tới model
            self.session.sent.clear();
        }
        let code = match outcome {
            Outcome::Answered
            | Outcome::Stopped(_)
            | Outcome::SideBySide
            | Outcome::Kept
            | Outcome::TooLong => "answered",
            Outcome::Unsure => "unsure",
            Outcome::Failed(_) => "error",
            Outcome::NotAllowed if self.is_summary() => "gated",
            // Chưa có gì được hỏi
            Outcome::Copied | Outcome::Superseded | Outcome::NotAllowed => return,
        };
        self.log(code, cx);
    }

    /// Giữ lại lượt vừa xong trên máy này. Người học không chờ và cũng không cần biết khi nó hỏng.
    pub(super) fn log(&mut self, outcome: &'static str, cx: &App) {
        let ai = self.models.ai.read(cx).service();
        let project = self.models.library.read(cx).project_id();
        let (Some(ai), Some(project), Some(step)) = (ai, project, &self.last) else {
            return;
        };
        let (op, trigger) = step.names();
        let question = || {
            let asked = self.typed.as_ref().and_then(|t| t.asked.clone());
            asked.or_else(|| Some(self.selected.as_ref()?.term.clone()))
        };
        let input = match step {
            Step::Dispute { .. } => Some(self.reason.read(cx).value().to_string()),
            Step::Find { guess: Some(guess) } => Some(guess.clone()),
            _ => self.turn.said.clone().or_else(question),
        };
        self.session.logged += 1;
        ai.log(TurnLog {
            project,
            op,
            session: self.session.id.to_string(),
            turn: self.session.logged,
            trigger,
            attempt: self.session.attempt,
            doc: self.doc,
            span: self.span,
            input,
            output: self.turn.record().to_string(),
            outcome,
            pages: self.session.sent.clone(),
            took_ms: self.session.started.elapsed().as_millis() as u64,
        });
    }

    /// Lời người học vừa được kiểm thì đoạn đó là "đã diễn đạt".
    fn save_attempt(&self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.models.library.read(cx).project_id();
        let (Some(project), Some(span), Some(said)) = (project, self.span, &self.turn.said) else {
            return;
        };
        let attempt = Attempt {
            doc: self.doc,
            span,
            said: said.clone(),
            parent: self.attempt,
            note: self.note.as_ref().map(|n| n.id),
            headline: self.turn.headline().map(Headline::code),
            result: self.turn.result().map(|r| r.to_string()),
        };
        let (models, run) = (self.models.clone(), self.session.runs);
        let saved = models.service.save_attempt(project, attempt, cx);
        // Thẻ có thể đóng trước khi ghi xong
        cx.spawn_in(window, async move |this, cx| {
            let saved = match saved.await {
                Ok(saved) => saved,
                Err(error) => {
                    let why = ShowError(format!("{error:#}"));
                    let tell = |window: &mut Window, cx: &mut App| models.dispatch(why, window, cx);
                    cx.update(tell).ok();
                    return;
                }
            };
            let keep = |this: &mut Self, _: &mut Context<Self>| {
                this.attempt = Some(saved.id);
                if this.session.runs == run {
                    this.session.attempt = Some(saved.id);
                }
            };
            this.update(cx, keep).ok();
            models.library.update(cx, |library, cx| {
                library.said(project, saved.expressed);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn failed(&mut self, error: AiError, window: &mut Window, cx: &mut Context<Self>) {
        eprintln!("zbook: AI không trả lời được: {error}");
        let why = match error {
            AiError::Unavailable(_) => {
                self.stop_with(Trouble::Stopped, window, cx);
                (self.trouble, self.waiting) = (None, self.last.clone());
                return;
            }
            AiError::Rejected(_) => s::AI_REFUSED,
            AiError::Transport(_) | AiError::Source(_) => s::AI_FAILED,
        };
        self.stop_with(Trouble::Other(why), window, cx);
    }

    /// Tìm xong mà chưa hỏi model: chờ người học chọn.
    pub(super) fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.running = None;
        self.keep_focus(window, cx);
        cx.notify();
    }

    /// Nút "Dừng". Kết luận đã hiện, chỉ còn câu nối ý đang viết, thì dừng là thôi câu đó.
    fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let checking = matches!(self.last, Some(Step::Check { .. }));
        if checking && self.turn.headline().is_some() {
            self.hear(TurnEvent::Done(Outcome::Answered), window, cx);
        } else {
            self.log("cancelled", cx);
            self.stop_with(Trouble::Stopped, window, cx);
        }
    }

    /// Lượt không xong: trở lại lượt trước, chữ đang viết còn nguyên trong ô.
    fn stop_with(&mut self, trouble: Trouble, window: &mut Window, cx: &mut Context<Self>) {
        self.running = None;
        self.turn = self.before.take().unwrap_or_default();
        self.trouble = Some(trouble);
        self.keep_focus(window, cx);
        cx.notify();
    }

    pub(super) fn give_up(
        &mut self,
        why: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_with(Trouble::Other(why), window, cx);
    }

    /// Bàn phím đang ở trong thẻ thì đưa nó vào ô viết vừa hiện. Đang gõ ở nơi khác thì để yên.
    fn keep_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.is_none() && self.focus.contains_focused(window, cx) {
            self.enter(window, cx);
        }
    }

    fn clear_words(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    /// "Sửa và kiểm lại": con trỏ về lời đã viết, chọn sẵn cụm lệch.
    fn fix(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = true;
        let wrong = self.turn.first_wrong();
        if self.note.is_some() {
            cx.emit(CardEvent::Fix(wrong));
            return cx.notify();
        }
        self.input.update(cx, |input, cx| {
            // Lời gửi đi đã bỏ khoảng trắng hai đầu, còn trong ô thì chưa
            let value = input.value();
            let (end, lead) = (value.len(), value.len() - value.trim_start().len());
            let wrong = wrong.map(|w| w.start + lead..w.end + lead);
            let range = wrong.filter(|w| w.end <= end).unwrap_or(end..end);
            input.focus(window, cx);
            input.set_selected_range(range, cx);
        });
        cx.notify();
    }

    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.menu.take().is_some() || self.disputing.take().is_some() {
            self.enter(window, cx);
        } else if !self.keep_question(window, cx) {
            cx.emit(CardEvent::Fold);
        }
    }

    // Menu "…"

    fn more(&self) -> Vec<More> {
        let mut more = Vec::new();
        if self.typed.as_ref().is_some_and(|t| !t.is_open()) {
            return more;
        }
        let explain = |ask: &AskSession| {
            ask.turn() != guide::Turn::New && ask.explain_button() == ExplainButton::InMenu
        };
        if self.running.is_none() && self.asking.as_ref().is_some_and(explain) {
            more.push(More::Explain);
        }
        if self.kind == Kind::Check && self.note.is_none() && self.turn.outcome.is_some() {
            more.push(More::SaveWords);
        }
        if self.turn.outcome.is_some() && self.turn.explains() {
            more.push(More::CopyWords);
        }
        if !self.turn.sources().is_empty() {
            more.push(More::CopyQuote);
        }
        if self.place_to_mark().is_some() {
            more.push(More::Stuck);
        }
        more
    }

    /// Đoạn được hỏi. Câu tự gõ thì là câu gốc đầu tiên thẻ đã dẫn.
    fn place_to_mark(&self) -> Option<MarkStuck> {
        if let Some(span) = self.span {
            let (doc, quote) = (self.doc, String::new());
            return Some(MarkStuck { doc, span, quote });
        }
        let sources = self.turn.sources();
        let first = sources.first()?;
        let SourceRef { doc, page, .. } = *first.source();
        let start = TextPos { page, ch: 0 };
        Some(MarkStuck {
            doc,
            span: (start, start),
            quote: first.text().to_owned(),
        })
    }

    /// Dấu còn vướng của đoạn được hỏi.
    fn marked(&self) -> Option<i64> {
        let place = self.place_to_mark()?;
        // Câu gốc đã được nối dòng, còn chữ trong kho thì chưa
        let letters = |text: &str| -> String {
            let text = normalize_str(text, Form::Fold);
            text.chars().filter(|c| c.is_alphanumeric()).collect()
        };
        let quote = letters(&place.quote);
        let same = |m: &&StuckMark| match quote.is_empty() {
            true => (m.start, m.end) == place.span,
            false => m.start.page == place.span.0.page && letters(&m.quote) == quote,
        };
        self.stuck.list.iter().find(same).map(|m| m.id)
    }

    /// Đọc lại các dấu khi có dấu đổi, hoặc khi thẻ bắt đầu nói tới một PDF khác.
    fn load_stuck(&mut self, cx: &mut Context<Self>) {
        let Some(place) = self.place_to_mark() else {
            return;
        };
        let of = Some((place.doc, self.models.library.read(cx).passages_version));
        if self.stuck.of == of {
            return;
        }
        self.stuck.of = of;
        let marks = self.models.service.stuck(place.doc, cx);
        self.stuck.loading = Some(cx.spawn(async move |this, cx| {
            let marks = marks.await;
            this.update(cx, |this, cx| match marks {
                Ok(marks) => {
                    this.stuck.list = marks;
                    cx.notify();
                }
                Err(error) => eprintln!("zbook: không đọc được các đoạn còn vướng: {error:#}"),
            })
            .ok();
        }));
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.more().get(index).copied();
        self.menu = None;
        self.enter(window, cx);
        match chosen {
            Some(More::Explain) => self.run(Step::Ask(AskEvent::ExplainStep), window, cx),
            Some(More::SaveWords) => self.save_words(cx),
            Some(More::CopyWords) => {
                let block = self.for_note(cx);
                cx.write_to_clipboard(ClipboardItem::new_string(block));
            }
            Some(More::CopyQuote) => {
                let quotes = self.turn.sources();
                let quotes: Vec<_> = quotes.iter().map(|q| s::quoted(q.text())).collect();
                cx.write_to_clipboard(ClipboardItem::new_string(quotes.join("\n")));
            }
            Some(More::Stuck) => match (self.marked(), self.place_to_mark()) {
                (Some(passage), _) => {
                    let stuck = false;
                    (self.models).dispatch(SetStuck { passage, stuck }, window, cx)
                }
                (None, Some(mark)) => self.models.dispatch(mark, window, cx),
                (None, None) => {}
            },
            None => {}
        }
        cx.notify();
    }

    /// Lời của AI ở lượt này, thành khối "Từ AI" khi dán vào ghi chú. Câu dẫn không phải kiến thức nên không có ở đây.
    fn for_note(&self, cx: &App) -> String {
        let term = (self.selected.as_ref()).filter(|_| self.kind == Kind::Define);
        let term = term.map(|s| &*s.term).filter(|t| is_term(t));
        let what = match self.kind {
            Kind::Define => s::DEFINE,
            _ if self.is_summary() => s::SUMMARY,
            _ => s::EXPLANATION,
        };
        let library = self.models.library.read(cx);
        let (mut lines, mut pages) = (Vec::new(), Vec::new());
        for event in &self.turn.lines {
            match event {
                TurnEvent::Step(step) => lines.push(s::this_step(step.text())),
                TurnEvent::General(general) => lines.push(s::general_knowledge(general.text())),
                TurnEvent::Sentence { source, text } => {
                    lines.push(text.text().to_owned());
                    let at = source.source();
                    let page = library.pdf(at.doc).map(|pdf| PageLink {
                        doc_prefix: pdf.link,
                        title: pdf.title.to_string(),
                        page: at.page,
                    });
                    pages.extend(page.filter(|page| !pages.contains(page)));
                }
                _ => {}
            }
        }
        ai_block(&s::from_ai(what, term), &lines, &pages)
    }

    fn save_words(&self, cx: &mut Context<Self>) {
        // Đang sửa thì lời của người học là chữ đang ở trong ô, không phải bản đã kiểm
        let said = match self.editing {
            true => self.words(cx),
            false => self.turn.said.clone().unwrap_or_default(),
        };
        cx.emit(CardEvent::ToNote(said));
    }

    fn is_right(&self) -> bool {
        self.turn.headline().is_some_and(|h| h.is_correct())
    }

    fn is_wide(&self) -> bool {
        self.note.as_ref().is_some_and(|n| n.wide)
    }

    /// Đoạn đang chọn dài hơn mức AI đọc được một lần.
    fn is_cut(&self) -> bool {
        self.selected.as_ref().is_some_and(|s| s.cut)
    }

    fn move_in_menu(&mut self, by: isize, cx: &mut Context<Self>) {
        let len = self.more().len();
        if let Some(on) = self.menu.as_mut().filter(|_| len > 0) {
            *on = (*on as isize + by).rem_euclid(len as isize) as usize;
            cx.notify();
        }
    }

    fn menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let on = self.menu?;
        let entries: Vec<MenuEntry> = (self.more().into_iter())
            .map(|more| {
                let (icon, label) = match more {
                    More::Explain => (IconName::TextQuote, s::EXPLAIN_STEP),
                    More::SaveWords => (IconName::NotebookPen, s::SAVE_MY_WORDS),
                    More::CopyWords if self.kind == Kind::Define => {
                        (IconName::Copy, s::COPY_MEANING)
                    }
                    More::CopyWords if self.is_summary() => (IconName::Copy, s::COPY_SUMMARY),
                    More::CopyWords => (IconName::Copy, s::COPY_EXPLANATION),
                    More::CopyQuote => (IconName::Quote, s::COPY_QUOTE),
                    More::Stuck if self.marked().is_some() => (IconName::Flag, s::UNMARK_STUCK),
                    More::Stuck => (IconName::Flag, s::MARK_STUCK),
                };
                MenuItem::new(icon, label, ListConfirm).into()
            })
            .collect();
        let (hover, choose) = (cx.weak_entity(), cx.weak_entity());
        let rows = menu_list(
            &entries,
            Some(on),
            cx,
            move |index, _, cx| {
                let light = |this: &mut Self, cx: &mut Context<Self>| {
                    if this.menu.is_some_and(|on| on != index) {
                        this.menu = Some(index);
                        cx.notify();
                    }
                };
                hover.update(cx, light).ok();
            },
            move |index, window, cx| {
                let done = choose.update(cx, |this, cx| this.choose(index, window, cx));
                done.ok();
            },
        );
        let menu = float(cx)
            .id("card-menu")
            .role(Role::Menu)
            .aria_label(s::MORE_ACTIONS)
            .key_context(LIST)
            .track_focus(&self.menu_focus)
            .on_action(cx.listener(|this, _: &ListUp, _, cx| this.move_in_menu(-1, cx)))
            .on_action(cx.listener(|this, _: &ListDown, _, cx| this.move_in_menu(1, cx)))
            .on_action(cx.listener(|this, _: &ListConfirm, window, cx| {
                if let Some(on) = this.menu {
                    this.choose(on, window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                (this.menu, this.menu_shut) = (None, Shut::by(event));
                // Bấm vào chỗ khác thì chỗ đó tự nhận bàn phím sau lệnh này
                if this.note.is_none() {
                    this.enter(window, cx);
                }
                cx.notify();
            }))
            .absolute()
            .top(px(metrics::CARD_HEAD - space::S2))
            .right(px(space::S8))
            .w(px(metrics::CARD_MENU_W))
            .p(px(space::S4))
            .occlude()
            .children(rows);
        Some(menu.into_any_element())
    }

    // Vẽ

    fn head(&self, cx: &mut Context<Self>) -> Div {
        let t = theme(cx);
        let view = cx.entity();
        let fold = {
            let view = view.clone();
            let label = match self.note {
                Some(_) => s::FOLD_BLOCK,
                None => s::FOLD_CARD,
            };
            IconButton::new("fold", IconName::Minus, label)
                .small()
                .key(keys::CANCEL)
                .on_click(move |_, _, cx| view.update(cx, |_, cx| cx.emit(CardEvent::Fold)))
        };
        let more = (!self.more().is_empty()).then(|| {
            IconButton::new("more", IconName::Ellipsis, s::MORE_ACTIONS)
                .small()
                .pressed(self.menu.is_some())
                .when(self.menu.is_some(), IconButton::no_tip)
                .on_click(move |event, window, cx| {
                    view.update(cx, |this, cx| {
                        // Bấm lại nút lúc menu đang mở là để đóng nó
                        if this.menu_shut.take(event) {
                            return;
                        }
                        this.menu = Some(0);
                        window.focus(&this.menu_focus, cx);
                        cx.notify();
                    })
                })
        });
        div()
            .flex_none()
            .h_row()
            .gap(px(space::S8))
            .h(px(metrics::CARD_HEAD))
            .pl(px(space::S12))
            .pr(px(space::S6))
            .border_b_1()
            .border_color(t.border_subtle)
            .text(text::LABEL)
            .medium()
            .child(icon(self.kind.icon(), size::ICON, t.accent))
            .child(div().flex_1().child(self.kind.label()))
            .when(self.note.is_some(), |d| {
                d.child(look::small(s::NOT_IN_THE_NOTE, cx).pr(px(space::S4)))
            })
            .children(more)
            .child(fold)
    }

    /// "tr. 142", kèm tên file khi là file khác.
    pub(super) fn place(&self, at: SourceRef, cx: &App) -> String {
        if at.doc == self.doc {
            return s::page(at.page.display());
        }
        let title = self.models.library.read(cx).pdf(at.doc);
        let title = title.map(|p| p.title.to_string()).unwrap_or_default();
        s::file_page(&title, at.page.display())
    }

    fn chip(&self, source: &Cited, id: &mut usize, cx: &mut Context<Self>) -> Div {
        *id += 1;
        // Đoạn đang chọn thì người học đang đọc nó, không cần nhắc
        let unread = !self.has_passage() && !source.source().is_read;
        let label = self.place(*source.source(), cx);
        let (view, source) = (cx.weak_entity(), source.clone());
        let chip = look::chip(("source", *id), label, cx, move |_, cx| {
            let show = CardEvent::Show(source.clone());
            view.update(cx, |_, cx| cx.emit(show)).ok();
        });
        div()
            .h_row()
            .gap(px(space::S4))
            .child(chip)
            .when(unread, |d| d.child(tag(s::UNREAD, Tone::Plain, None, cx)))
    }

    fn cited(&self, source: &Cited, id: &mut usize, cx: &mut Context<Self>) -> Div {
        div()
            .v_stack()
            .items_start()
            .gap(px(space::S4))
            .child(look::quote(source.text(), cx))
            .child(self.chip(source, id, cx))
    }

    fn remark(&self, remark: &Remark, label: Label, id: &mut usize, cx: &mut Context<Self>) -> Div {
        let block = div()
            .v_stack()
            .items_start()
            .gap(px(space::S4))
            .child(look::verdict(Verdict::Of(label), cx))
            .child(remark.why.text().to_owned());
        // Lần thử cuối thì cho thấy cả câu gốc
        match self.turn.outcome {
            Some(Outcome::Stopped(_)) => block.child(self.cited(&remark.source, id, cx)),
            _ => block.child(self.chip(&remark.source, id, cx)),
        }
    }

    fn claim(
        &self,
        claim: &ClaimResult,
        id: &mut usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let said = self.turn.said.as_deref().unwrap_or_default();
        let sentence = said.get(claim.span.clone()).unwrap_or_default();
        let fresh = (self.earlier.as_ref()).is_some_and(|e| !e.contains(sentence));
        let start = claim.span.start;
        let note = match claim.label {
            Label::NotInSource => Some(s::MAY_STILL_HOLD.to_owned()),
            Label::Unsure if claim.source.is_some() => Some(s::CANNOT_TELL.to_owned()),
            _ => (claim.why.as_ref().map(|w| w.text()))
                .filter(|why| why.split_whitespace().count() >= WHY_WORDS)
                .map(str::to_owned),
        };
        // Chữ của ghi chú đổi trong lúc đang gõ lý do thì ô đó vẫn phải còn
        let asking = self.disputing == Some(start);
        let idle = self.running.is_none() && (asking || !self.is_editing());
        let dispute = (idle && claim.label == Label::Conflict).then(|| {
            if asking {
                self.dispute_box(start, window, cx).into_any_element()
            } else {
                let view = cx.entity();
                Button::new(("disagree", start), s::DISAGREE)
                    .ghost()
                    .on_click(move |_, window, cx| {
                        view.update(cx, |this, cx| {
                            this.disputing = Some(start);
                            let same = this.reason_for.replace(start) == Some(start);
                            this.reason.update(cx, |reason, cx| {
                                if !same {
                                    reason.set_value("", window, cx);
                                }
                                reason.focus(window, cx);
                            });
                            cx.notify();
                        })
                    })
                    .into_any_element()
            }
        });
        div()
            .v_stack()
            .items_start()
            .gap(px(space::S4))
            .child(
                div()
                    .h_row()
                    .gap(px(space::S8))
                    .child(look::verdict(Verdict::Of(claim.label), cx))
                    .when(fresh, |d| {
                        d.child(tag(s::JUST_CHECKED, Tone::Plain, None, cx))
                    }),
            )
            .map(|d| {
                let mine = look::own_words(said, &claim.span, claim.wrong.as_ref(), cx);
                let theirs = (claim.source.as_ref()).map(|source| self.cited(source, id, cx));
                if self.is_wide() {
                    d.child(look::halves(mine, theirs))
                } else {
                    d.child(mine).children(theirs)
                }
            })
            .children(note)
            .children(dispute)
    }

    fn dispute_box(&self, at: usize, window: &Window, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let send = {
            let view = view.clone();
            Button::new("read-again", s::READ_AGAIN).on_click(move |_, window, cx| {
                view.update(cx, |this, cx| this.run(Step::Dispute { at }, window, cx))
            })
        };
        let stop =
            Button::new("never-mind", s::NEVER_MIND)
                .ghost()
                .on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.disputing = None;
                        this.rest(window, cx);
                        cx.notify();
                    })
                });
        div()
            .v_stack()
            .w_full()
            .gap(px(space::S8))
            .child(field(&self.reason, s::WHY_DISAGREE, None, window, cx))
            .child(div().h_row().gap(px(space::S8)).child(send).child(stop))
    }

    fn event(
        &self,
        event: &TurnEvent,
        last_of_source: bool,
        id: &mut usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let said = self.turn.said.as_deref().unwrap_or_default();
        let stack = || div().v_stack().items_start().gap(px(space::S4));
        Some(match event {
            TurnEvent::Quote(source) => self.cited(source, id, cx),
            TurnEvent::OnTrack(r) => self.remark(r, Label::Match, id, cx),
            TurnEvent::OffTrack(r) => self.remark(r, Label::Conflict, id, cx),
            TurnEvent::Hint(hint) => div().child(hint.text().to_owned()),
            // Câu hỏi dẫn: chỗ duy nhất cần trả lời
            TurnEvent::Question(question) => div().medium().child(question.text().to_owned()),
            TurnEvent::Step(step) => div()
                .text(text::LABEL)
                .text_color(theme(cx).text_secondary)
                .child(s::this_step(step.text())),
            TurnEvent::Sentence { source, text } => stack()
                .child(text.text().to_owned())
                .when(last_of_source, |d| d.child(self.chip(source, id, cx))),
            TurnEvent::General(general) => stack()
                .child(tag(s::GENERAL_KNOWLEDGE, Tone::Plain, None, cx))
                .child(general.text().to_owned()),
            TurnEvent::Claim(claim) => self.claim(claim, id, window, cx),
            TurnEvent::Rechecking(span) => stack()
                .child(look::verdict(Verdict::Checking, cx))
                .child(look::own_words(said, span, None, cx)),
            TurnEvent::Beside { span, source } => {
                let mine = look::own_words(said, span, None, cx);
                let theirs = self.cited(source, id, cx);
                if self.is_wide() {
                    look::halves(mine, Some(theirs))
                } else {
                    stack().child(mine).child(theirs)
                }
            }
            TurnEvent::Missing(sources) => {
                let mut block = stack().child(look::verdict(Verdict::Missing, cx));
                for source in sources {
                    let words = source.text().split_whitespace().take(OPENING);
                    let opening = words.collect::<Vec<_>>().join(" ");
                    block = block
                        .child(s::missing_at(&opening))
                        .child(self.chip(source, id, cx));
                }
                block
            }
            TurnEvent::Headline(line) => div().text(text::DIALOG_TITLE).child(line.to_string()),
            TurnEvent::LinkQuestion(question) => stack()
                .child(look::small(s::LINK_IDEAS, cx))
                .child(question.text().to_owned()),
            // Đoạn đang bôi đen thì người học đang nhìn thấy cả đoạn
            TurnEvent::Outline(items) if !self.has_passage() => self.outline(items, cx),
            TurnEvent::Status(_)
            | TurnEvent::Done(_)
            | TurnEvent::Outline(_)
            | TurnEvent::AlsoUnread(_) => return None,
        })
    }

    fn outline(&self, items: &[OutlineItem], cx: &mut Context<Self>) -> Div {
        let rows = items.iter().take(OUTLINE_SHOWN).enumerate();
        let rows = rows.map(|(i, item)| {
            let (view, at) = (cx.weak_entity(), item.source);
            let chip = look::chip(("outline", i), self.place(at, cx), cx, move |_, cx| {
                view.update(cx, |_, cx| cx.emit(CardEvent::Go(at))).ok();
            });
            let title = div().flex_1().min_w_0().truncate();
            (div().h_row().gap(px(space::S8)))
                .child(title.child(item.title.clone()))
                .child(chip)
        });
        let rows: Vec<_> = rows.collect();
        let more = items.len().saturating_sub(OUTLINE_SHOWN);
        (div().v_stack().gap(px(space::S6)))
            .children(rows)
            .when(more > 0, |d| {
                let secondary = theme(cx).text_secondary;
                d.child(div().text_color(secondary).child(s::more_items(more)))
            })
    }

    /// Phần của lượt đang hiện.
    fn told(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        let mut id = 0;
        let term = self.selected.as_ref().map(|s| &s.term);
        if self.kind == Kind::Define
            && let Some(term) = term.filter(|t| is_term(t))
        {
            out.push(div().semibold().child(term.clone()).into_any_element());
        }
        if self.kind == Kind::Ask
            && let Some(said) = &self.turn.said
        {
            let words = div()
                .v_stack()
                .child(look::small(s::YOU_WROTE, cx))
                .child(said.clone());
            out.push(words.into_any_element());
            out.push(look::line(cx).into_any_element());
        }
        // Kết luận không kèm nhận xét nào hiện được thì vẫn phải nói ra
        let has = |f: fn(&TurnEvent) -> bool| self.turn.lines.iter().any(f);
        let verdict = match &self.turn.outcome {
            Some(Outcome::Stopped(Stop::NotYet))
                if !has(|l| matches!(l, TurnEvent::OffTrack(_))) =>
            {
                Some(s::NOT_MATCHED)
            }
            Some(Outcome::Stopped(Stop::Unjudged)) => Some(s::NOT_JUDGED),
            Some(Outcome::Kept) => Some(s::STILL_NOT_MATCHED),
            Some(Outcome::SideBySide) => Some(s::COMPARE_YOURSELF),
            // Lời dẫn bị giữ lại, chỉ còn câu gốc: nói ra, để thẻ không như đang hỏng
            Some(Outcome::Answered)
                if self.kind == Kind::Ask
                    && !self.turn.lines.is_empty()
                    && self
                        .turn
                        .lines
                        .iter()
                        .all(|l| matches!(l, TurnEvent::Quote(_))) =>
            {
                Some(match self.turn.said {
                    Some(_) => s::NO_REMARK,
                    None => s::NO_LEAD,
                })
            }
            _ => None,
        };
        out.extend(verdict.map(|line| div().child(line).into_any_element()));
        if self.turn.outcome == Some(Outcome::Stopped(Stop::Match))
            && !has(|l| matches!(l, TurnEvent::OnTrack(_)))
        {
            let label = Verdict::Of(Label::Match);
            out.push(look::verdict(label, cx).into_any_element());
        }
        let next_source = |at: usize| match self.turn.lines.get(at + 1) {
            Some(TurnEvent::Sentence { source, .. }) => Some(source.clone()),
            _ => None,
        };
        let mut heads = self.is_wide();
        for (at, event) in self.turn.lines.iter().enumerate() {
            use TurnEvent::{Beside, Claim, Rechecking};
            let idea = matches!(event, Claim(_) | Rechecking(_) | Beside { .. });
            if idea && std::mem::take(&mut heads) {
                let (mine, theirs) = (s::YOUR_WORDS, s::THE_SOURCE);
                let heads = look::halves(look::small(mine, cx), Some(look::small(theirs, cx)));
                out.push(heads.into_any_element());
            }
            let last = match event {
                TurnEvent::Sentence { source, .. } => next_source(at).as_ref() != Some(source),
                _ => true,
            };
            let block = self.event(event, last, &mut id, window, cx);
            out.extend(block.map(IntoElement::into_any_element));
        }
        out
    }

    fn body(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.waiting.is_some() {
            return self.not_ready(cx);
        }
        let mut out = self.typed_part(window, cx);
        if self.is_cut() {
            let line = match self.kind {
                Kind::Check => s::TOO_LONG_TO_CHECK,
                _ => s::READS_ONLY_THE_START,
            };
            out.push(look::small(line, cx).into_any_element());
        }
        let words = self.writing().then(|| {
            let label = match self.kind {
                Kind::Ask if self.typed.as_ref().is_some_and(Typed::is_guessing) => s::YOUR_GUESS,
                Kind::Check => s::OWN_WORDS,
                _ if self.is_summary() => s::WRITE_MAIN_IDEA,
                _ => s::YOUR_ANSWER,
            };
            look::area(&self.input, label, window, cx).into_any_element()
        });
        let first = self.kind == Kind::Check;
        if first && self.writing() && !self.is_editing() {
            out.push(div().child(s::HOW_DO_YOU_SEE_IT).into_any_element());
        }
        // Kiểm tra: ô viết ở trên, nhãn cũ còn nguyên bên dưới trong lúc sửa. Hỏi: ô viết dưới câu dẫn.
        if first {
            out.extend(words);
            out.extend(self.trouble_line(cx));
            out.extend(self.told(window, cx));
        } else {
            // Đang sửa câu hỏi thì lượt cũ chờ ở đó, không hiện
            if self.typed.as_ref().is_none_or(Typed::is_open) {
                out.extend(self.told(window, cx));
                out.extend(self.under_outline());
            }
            out.extend(words);
            out.extend(self.trouble_line(cx));
        }
        if self.running.is_some() {
            out.push(self.status(cx).into_any_element());
        }
        out
    }

    fn trouble_line(&self, cx: &App) -> Option<AnyElement> {
        let line = match self.trouble? {
            // Đã trở lại lượt trước thì không cần nói thêm
            Trouble::Stopped if self.writing() || !self.turn.is_empty() => return None,
            Trouble::Stopped => s::STOPPED,
            Trouble::Copied => s::TOO_CLOSE,
            Trouble::Other(why) => why,
        };
        let line = div()
            .id("card-trouble")
            .role(Role::Status)
            .text_color(theme(cx).text_secondary)
            .child(line);
        Some(line.into_any_element())
    }

    fn status(&self, cx: &App) -> impl IntoElement + use<> {
        let line: String = match self.turn.status {
            _ if matches!(self.last, Some(Step::Find { .. })) => s::AI_SEARCHING.into(),
            Some(Status::Starting) if !self.models.ai.read(cx).info().state.is_up() => {
                s::AI_STARTING.into()
            }
            _ if matches!(self.last, Some(Step::Summary { again: true, .. })) => {
                s::AI_SUMMING_UP.into()
            }
            None | Some(Status::Starting | Status::FindingSource) => s::AI_READING.into(),
            Some(Status::CheckingHint) => s::AI_CHECKING_HINT.into(),
            Some(Status::KeyPoints) => s::AI_KEY_POINTS.into(),
            Some(Status::Comparing { done, total }) => s::comparing(done + 1, total),
            Some(Status::Coverage) => s::AI_COVERAGE.into(),
            Some(Status::SecondCheck) => s::AI_SECOND_CHECK.into(),
        };
        waiting_line(line, cx)
    }

    /// AI chưa dùng được: nói vì sao, câu hỏi vẫn được giữ.
    fn not_ready(&self, cx: &App) -> Vec<AnyElement> {
        let ai = self.models.ai.read(cx);
        let secondary = theme(cx).text_secondary;
        let mut out: Vec<AnyElement> = Vec::new();
        match ai.info().state {
            AiState::NoModel => {
                let suggested = default_model();
                match ai.info().download() {
                    Some(download) => {
                        let name = find(&download.id).map(|m| &*m.name);
                        let name = div().medium().child(name.unwrap_or_default());
                        out.push(name.into_any_element());
                        let line = div().text_color(secondary).child(s::download(download));
                        out.push(line.into_any_element());
                        if download.got > 0 {
                            out.push(progress(download.part(), cx).into_any_element());
                        }
                        if download.is_running() {
                            let hint = div().text_color(secondary).child(s::READ_ON);
                            out.push(hint.into_any_element());
                        }
                    }
                    None => {
                        let need = s::needs_model(&suggested.name, suggested.size);
                        out.push(div().child(need).into_any_element());
                    }
                }
            }
            AiState::Checking => {
                out.push(waiting_line(s::CHECKING_MODEL.into(), cx).into_any_element())
            }
            AiState::Failed | AiState::Off | AiState::NoRuntime => {
                out.push(div().child(s::AI_DOWN).into_any_element())
            }
            _ => out.push(div().child(s::AI_WAITING).into_any_element()),
        }
        if let Some(problem) = ai.problem() {
            let problem = div().text_color(theme(cx).danger).child(s::failed(problem));
            out.push(problem.into_any_element());
        }
        out
    }

    pub(super) fn send_button(&self, label: &'static str, cx: &mut Context<Self>) -> Button {
        let refused = self.kind == Kind::Check && self.is_cut();
        let filled = !self.words(cx).is_empty() && !refused;
        let send = Button::new("send", label)
            .disabled(!filled)
            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx)));
        if filled { send.primary() } else { send }
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.is_idle()
            && let Some(buttons) = self.typed_buttons(cx)
        {
            return buttons;
        }
        let buttons = self.turn_buttons(cx).into_iter();
        buttons.map(IntoElement::into_any_element).collect()
    }

    /// Chưa có model: tải, tải tiếp, hoặc chỉ file có sẵn.
    fn model_buttons(&self, cx: &Context<Self>) -> Vec<Button> {
        let info = self.models.ai.read(cx).info();
        let ask = |act: fn(&mut Ai, &str, &mut Context<Ai>), id: &str| {
            let id = id.to_owned();
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.models.ai.update(cx, |ai, cx| act(ai, &id, cx));
                // Nút vừa bấm sắp biến mất
                this.rest(window, cx);
            })
        };
        let pick = Button::new("pick-model", s::PICK_MODEL)
            .icon(IconName::FolderOpen)
            .on_click(ask(|ai, _, cx| ai.pick_model(cx), ""));
        let have = info.ready.first().and_then(|file| find(&file.id));
        let get = match (info.download(), have) {
            (Some(download), _) if download.state == Loading::Checking => return Vec::new(),
            (Some(download), _) if download.is_running() => {
                let stop = Button::new("pause-model", s::PAUSE_DOWNLOAD).icon(IconName::Pause);
                return vec![stop.on_click(ask(|ai, _, cx| ai.pause_download(cx), ""))];
            }
            (Some(download), _) if download.needs_folder() => {
                Button::new("move-model", s::OTHER_DRIVE)
                    .icon(IconName::FolderOpen)
                    .on_click(ask(Ai::download_elsewhere, &download.id))
            }
            (Some(download), _) => {
                let (label, sign) = match download.state {
                    Loading::Paused => (s::RESUME_DOWNLOAD, IconName::Play),
                    Loading::Damaged => (s::RELOAD, IconName::RotateCw),
                    _ => (s::RETRY, IconName::RotateCw),
                };
                (Button::new("get-model", label).icon(sign))
                    .on_click(ask(Ai::download, &download.id))
            }
            (None, Some(model)) => Button::new("use-model", s::use_model(&model.name))
                .on_click(ask(Ai::switch_model, &model.id)),
            (None, None) => {
                let model = default_model();
                Button::new("get-model", s::get_model(model.size))
                    .icon(IconName::Download)
                    .on_click(ask(Ai::download, &model.id))
            }
        };
        vec![get.primary(), pick]
    }

    fn turn_buttons(&self, cx: &mut Context<Self>) -> Vec<Button> {
        let view = cx.entity();
        let button = |id: &'static str,
                      label: &'static str,
                      act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let view = view.clone();
            Button::new(id, label)
                .on_click(move |_, window, cx| view.update(cx, |this, cx| act(this, window, cx)))
        };
        if self.waiting.is_some() {
            return match self.models.ai.read(cx).info().state {
                AiState::NoModel => self.model_buttons(cx),
                AiState::Checking => Vec::new(),
                _ => vec![
                    button("restart-ai", s::RETRY, |this, window, cx| {
                        let ai = this.models.ai.read(cx);
                        if ai.info().state.can_ask() {
                            if let Some(step) = this.waiting.take() {
                                this.run(step, window, cx);
                            }
                        } else if let Some(service) = ai.service() {
                            service.retry();
                        }
                    })
                    .icon(IconName::RotateCw),
                ],
            };
        }
        if self.running.is_some() {
            return vec![button("stop", s::STOP, Self::stop)];
        }
        let ask = |id, label, event: fn() -> AskEvent| {
            let view = view.clone();
            Button::new(id, label).on_click(move |_, window, cx| {
                view.update(cx, |this, cx| this.run(Step::Ask(event()), window, cx))
            })
        };
        let explain = || ask("explain", s::EXPLAIN_STEP, || AskEvent::ExplainStep);
        let rewrite = || {
            button("rewrite", s::REWRITE, |this, _, cx| {
                cx.emit(CardEvent::ToNote(this.words(cx)))
            })
            .icon(IconName::PenLine)
        };
        let mut send = |label| self.send_button(label, cx);
        let again = || {
            button("ask-again", s::ASK_AGAIN, |this, window, cx| {
                if let Some(step) = this.last.take() {
                    this.run(step, window, cx);
                }
            })
        };
        match self.kind {
            Kind::Ask if self.is_summary() => {
                self.summary_buttons(cx).unwrap_or_else(|| vec![again()])
            }
            Kind::Ask => match self.turn_of_guide() {
                guide::Turn::New => vec![again()],
                guide::Turn::Point => vec![
                    send(s::SEND),
                    ask("more-hint", s::MORE_HINT, || AskEvent::MoreHint).ghost(),
                ],
                guide::Turn::Respond => vec![send(s::SEND), explain().ghost()],
                guide::Turn::Stop(Stop::Match) => vec![rewrite()],
                guide::Turn::Stop(_) => vec![
                    explain(),
                    ask("try-again", s::RETRY, || AskEvent::Retry).ghost(),
                ],
                guide::Turn::Explain => vec![
                    rewrite(),
                    ask("next-step", s::NEXT_STEP, || AskEvent::NextStep).ghost(),
                ],
            },
            Kind::Check if self.trouble == Some(Trouble::Copied) => vec![
                send(s::RUN_CHECK).key(keys::CONFIRM_BESIDE),
                button("anyway", s::CHECK_ANYWAY, |this, window, cx| {
                    this.run(Step::Check { anyway: true }, window, cx)
                })
                .ghost(),
            ],
            Kind::Check if self.is_editing() => {
                vec![send(s::CHECK_AGAIN).key(keys::CONFIRM_BESIDE)]
            }
            Kind::Check if self.turn.outcome.is_none() => {
                vec![send(s::RUN_CHECK).key(keys::CONFIRM_BESIDE)]
            }
            Kind::Check if self.is_right() && self.note.is_some() => Vec::new(),
            Kind::Check if self.is_right() => {
                let save = button("save-words", s::SAVE_MY_WORDS, |this, _, cx| {
                    this.save_words(cx)
                });
                vec![save.icon(IconName::NotebookPen)]
            }
            Kind::Check => vec![button("fix", s::FIX_AND_CHECK, Self::fix).icon(IconName::PenLine)],
            Kind::Define if self.trouble.is_some() => vec![again()],
            Kind::Define => Vec::new(),
        }
    }
}

/// Số từ đầu câu được nhắc để chỉ chỗ của ý còn thiếu.
const OPENING: usize = 5;
/// Lời giải thích ngắn hơn mức này ("ngược lại") không nói thêm gì ngoài nhãn, nên không hiện.
const WHY_WORDS: usize = 4;
/// Số mục của dàn ý được kể ra.
const OUTLINE_SHOWN: usize = 12;
/// Đoạn bôi đen dài hơn mức này thì không phải một thuật ngữ, không nhắc lại ở đầu thẻ.
const TERM_SHOWN: usize = 80;

fn pages_of(passages: &PassageSet) -> Vec<SourceRef> {
    let mut pages: Vec<_> = passages.passages().iter().map(|p| p.source).collect();
    pages.dedup();
    pages
}

fn is_term(words: &str) -> bool {
    words.chars().count() <= TERM_SHOWN
}

fn waiting_line(line: String, cx: &App) -> impl IntoElement + use<> {
    let ink = theme(cx).text_secondary;
    div()
        .id("card-status")
        .role(Role::Status)
        .h_row()
        .gap(px(space::S8))
        .text_color(ink)
        .child(spinner("card-spinner", size::ICON, ink, cx))
        .child(line)
}

impl Render for Card {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.load_stuck(cx);
        let running = self.running.is_some();
        let slow = (self.models.ai.read(cx).info().speed.why_slow()).filter(|_| running);
        let (body, buttons) = (self.body(window, cx), self.buttons(cx));
        let (head, menu) = (self.head(cx), self.menu(cx));
        let foot = self.typed_foot(cx);
        let t = theme(cx);
        let gone = (self.gone).map(|_| ("card-gone", IconName::TriangleAlert, s::PASSAGE_MISSING));
        let slow = slow.map(|why| ("card-slow", IconName::Gauge, why));
        let flat = self.note.is_some();
        // Trong ghi chú thì khối phẳng, và cuộn chuột trên nó là cuộn ghi chú
        let block = if flat {
            div()
                .bg(t.bg_chrome)
                .rounded(px(radius::CARD))
                .border_1()
                .border_color(t.border_subtle)
                .font_family(font::UI)
                .text_color(t.text_primary)
                .key_context(CHECK_BLOCK)
                .block_mouse_except_scroll()
        } else {
            float(cx).occlude()
        };
        block
            .id("ai-card")
            .test_support()
            .role(Role::Group)
            .aria_label(self.kind.label())
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::cancel))
            // Thẻ che chuột khỏi pane bên dưới, nên pane không tự biết là vừa được bấm
            .capture_any_mouse_down(cx.listener(|_, _, _, cx| cx.emit(CardEvent::Pressed)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .relative()
            .v_stack()
            .w_full()
            .when(!flat, |d| d.max_h_full())
            .text(text::UI)
            .child(head)
            .children(gone.into_iter().chain(slow).map(|(id, sign, why)| {
                div()
                    .id(id)
                    .test_support()
                    .flex_none()
                    .h_row()
                    .gap(px(space::S8))
                    .px(px(space::S12))
                    .py(px(space::S8))
                    .bg(t.warning_soft)
                    .text(text::LABEL)
                    .child(icon(sign, size::ICON, t.warning))
                    .child(div().flex_1().min_w_0().child(why))
            }))
            .child(
                div()
                    .id("card-body")
                    .flex_shrink(1.0)
                    .min_h_0()
                    .when(!flat, |d| d.overflow_y_scroll())
                    .child(
                        div()
                            .v_stack()
                            .gap(px(metrics::CARD_GAP))
                            .p(px(space::S12))
                            .children(body),
                    ),
            )
            .when(!buttons.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .h_row()
                        .flex_wrap()
                        .gap(px(space::S8))
                        .px(px(space::S12))
                        .pb(px(space::S12))
                        .children(buttons),
                )
            })
            .children(foot.map(|foot| {
                (div()
                    .flex_none()
                    .v_stack()
                    .px(px(space::S12))
                    .pb(px(space::S12)))
                .child(foot)
            }))
            .children(menu)
    }
}
