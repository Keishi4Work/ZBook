//! Thẻ AI neo vào đoạn đang đọc (docs/ui/ai.md mục 2). Mỗi pane mở một thẻ, thẻ khác thu thành chấm ở lề.

use super::quotes::free_top;
use super::source::PageText;
use super::{PageChars, PdfView, Selection, ViewAnchor, line_rects};
use crate::actions::OpenCompanion;
use crate::theme::tokens::{radius, size, space};
use crate::theme::{StyledExt, Theme, metrics, theme};
use crate::ui::{Tip, icon};
use crate::views::ai::{Card, CardEvent, Kind};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, Focusable, Hsla, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, StatefulInteractiveElement, Styled,
    Subscription, Window, accesskit::Role, div, px,
};
use gpui_kit::TestSupportExt;
use std::ops::Range;
use std::rc::Rc;
use zbook_core::PageIx;
use zbook_core::anchor::TextPos;
use zbook_core::gate::SourceRef;
use zbook_core::tuning::ANCHOR_MAX_PAGES;
use zbook_core::verify::Cited;
use zbook_core::workspace::{TabKind, Target};

use crate::strings as s;

#[derive(Default)]
pub(super) struct Cards {
    list: Vec<Pinned>,
    /// Câu tự gõ: thẻ bật lên từ nút "Hỏi" ở thanh dưới.
    typed: Option<TypedCard>,
    open: Option<Open>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Open {
    Pinned(usize),
    Typed,
}

struct TypedCard {
    /// Đoạn đang chọn lúc mở.
    about: Option<About>,
    card: Entity<Card>,
    _events: Subscription,
}

struct Pinned {
    about: About,
    card: Entity<Card>,
    _events: Subscription,
}

/// Đoạn mà một thẻ nói về. Chữ của trang có thể đổi khi file có bản mới hay trang được nhận dạng lại, nên đoạn được
/// tìm lại bằng chính chữ của nó.
struct About {
    at: Selection,
    /// Phần của đoạn nằm trên trang đầu.
    text: String,
    /// Chưa thấy đoạn trong chữ hiện tại. Thẻ vẫn mở được từ chấm ở đầu trang.
    lost: bool,
}

impl About {
    fn place(&self) -> Option<Selection> {
        (!self.lost).then_some(self.at)
    }

    fn page(&self) -> PageIx {
        self.at.ordered().0.page
    }

    /// Chữ của trang vừa được đọc. `true`: đoạn đã dời chỗ, tìm lại được, hoặc không còn.
    fn follow(&mut self, page: PageIx, chars: &[char]) -> bool {
        let near = self.at.ordered().0.ch;
        let now = on_first_page(self.at, chars);
        if self.page() != page || !self.lost && (now == self.text || self.text.is_empty()) {
            return false;
        }
        let was = self.lost;
        let found = find_quote(chars, &self.text, near);
        self.lost = found.is_none();
        let at = |ch| TextPos { page, ch };
        let place = found.unwrap_or(0..1);
        (self.at.anchor, self.at.head) = (at(place.start), at(place.end));
        if !self.lost {
            self.text = on_first_page(self.at, chars);
        }
        !(was && self.lost)
    }
}

fn on_first_page(at: Selection, chars: &[char]) -> String {
    let range = at.on_page(at.ordered().0.page, chars.len() as u32);
    let range = range.map_or(0..0, |r| r.start as usize..r.end as usize);
    chars[range].iter().collect()
}

impl Cards {
    /// Thẻ đang mở, và đoạn nó nói về nếu có.
    fn shown(&self) -> Option<(&Entity<Card>, Option<Selection>)> {
        match self.open? {
            Open::Pinned(at) => {
                let pinned = self.list.get(at)?;
                Some((&pinned.card, pinned.about.place()))
            }
            Open::Typed => {
                let typed = self.typed.as_ref()?;
                Some((&typed.card, typed.about.as_ref().and_then(About::place)))
            }
        }
    }

    fn about(&mut self) -> impl Iterator<Item = (&mut About, &Entity<Card>)> {
        let pinned = self.list.iter_mut().map(|p| (&mut p.about, &p.card));
        let typed = (self.typed.iter_mut()).filter_map(|t| Some((t.about.as_mut()?, &t.card)));
        pinned.chain(typed)
    }
}

/// Chỗ đặt thẻ, tính từ góc pane.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    /// Bên phải cột chữ: đỉnh ngang đầu đoạn, lùi vào khi sát đáy.
    Beside { left: f32, top: f32, width: f32 },
    /// Dưới đoạn, mép phải thẳng mép phải cột chữ.
    Below { left: f32, top: f32, width: f32 },
    /// Dính đáy pane: pane hẹp, hoặc đoạn cao gần bằng pane.
    Docked,
    /// Góc dưới trái, ngay trên nút "Hỏi".
    Corner,
}

/// `passage` là đỉnh và đáy của đoạn, `column` là mép trái và phải của cột chữ chứa nó.
fn spot(passage: (f32, f32), column: (f32, f32), pane: (f32, f32)) -> Spot {
    let gap = metrics::CARD_SIDE_GAP;
    let room = pane.0 - column.1 - gap * 2.0;
    if pane.0 < metrics::CARD_DOCK {
        return Spot::Docked;
    }
    if room >= metrics::CARD_MIN_W {
        return Spot::Beside {
            left: column.1 + gap,
            top: passage.0,
            width: room.min(size::AI_CARD),
        };
    }
    if passage.1 - passage.0 + metrics::CARD_ROOM + metrics::CARD_BELOW > pane.1 {
        return Spot::Docked;
    }
    let width = (column.1 - column.0).clamp(metrics::CARD_NARROW_W, size::AI_CARD);
    Spot::Below {
        left: (column.1 - width).min(pane.0 - width - gap).max(gap),
        top: passage.1 + metrics::CARD_BELOW,
        width,
    }
}

/// Chỗ của một câu trích trên trang, bỏ qua khoảng trắng và chỗ xuống dòng. Câu lặp lại thì lấy lần gần `near` nhất.
fn find_quote(chars: &[char], quote: &str, near: u32) -> Option<Range<u32>> {
    let want: Vec<char> = quote.chars().filter(|c| !c.is_whitespace()).collect();
    let solid = |(i, c): (usize, &char)| (!c.is_whitespace()).then_some(i);
    let solid: Vec<usize> = chars.iter().enumerate().filter_map(solid).collect();
    let last = solid.len().checked_sub(want.len())?;
    let here = |at: &usize| (want.iter().zip(&solid[*at..])).all(|(c, i)| chars[*i] == *c);
    let end = want.len().checked_sub(1)?;
    let range = |at: usize| solid[at] as u32..solid[at + end] as u32 + 1;
    let away = |r: &Range<u32>| r.start.saturating_sub(near) + (near + 1).saturating_sub(r.end);
    (0..=last).filter(here).map(range).min_by_key(away)
}

/// Chỗ của một câu gốc trong chữ của trang chứa nó.
fn quote_in(text: &PageText, source: &Cited, near: u32) -> Option<Selection> {
    let page = source.source().page;
    let range = find_quote(&text.chars, source.text(), near)?;
    let at = |ch| TextPos { page, ch };
    Some(Selection {
        anchor: at(range.start),
        head: at(range.end),
    })
}

impl PdfView {
    pub fn card(&self) -> Option<&Entity<Card>> {
        self.cards.shown().map(|(card, _)| card)
    }

    /// Mở thẻ cho đoạn đang chọn. Đã có thẻ cùng loại ở đúng đoạn đó thì mở lại nó.
    pub(super) fn open_card(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.filter(|s| !s.is_empty()) else {
            return;
        };
        let span = selection.ordered();
        if too_long(selection) {
            return self.error(s::ask_too_long(ANCHOR_MAX_PAGES), window, cx);
        }
        self.selection = None;
        self.close_bars();
        self.keep_tab(cx);
        let same = |p: &Pinned| {
            p.about.place().is_some_and(|at| at.ordered() == span) && p.card.read(cx).kind() == kind
        };
        let at = self.cards.list.iter().position(same);
        let at = at.unwrap_or_else(|| {
            let (doc, models) = (self.doc, self.models.clone());
            let card = cx.new(|cx| Card::new(kind, doc, span, models, window, cx));
            let events = cx.subscribe_in(&card, window, Self::card_event);
            self.cards.list.push(Pinned {
                about: self.about(selection),
                card,
                _events: events,
            });
            self.cards.list.len() - 1
        });
        self.show_card(Open::Pinned(at), window, cx);
    }

    /// Nút "Hỏi" ở thanh dưới: mở, đang mở thì thu lại.
    pub(super) fn toggle_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selection.is_some_and(|s| !s.is_empty());
        if self.asking_typed() && !selected {
            self.fold_card(window, cx);
        } else {
            self.ask_typed(window, cx);
        }
    }

    /// `Ctrl+J`: thẻ để tự gõ câu hỏi, đang gõ trong đó thì thu lại. Đang chọn một đoạn thì hỏi về đoạn đó.
    pub fn ask_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.models.ai.read(cx).shown() {
            return cx.propagate();
        }
        let about = self.selection.filter(|s| !s.is_empty());
        let inside = |c: &Entity<Card>| c.focus_handle(cx).contains_focused(window, cx);
        if about.is_none() && self.asking_typed() && self.card().is_some_and(inside) {
            self.fold_card(window, cx);
            return;
        }
        if about.is_some_and(too_long) {
            return self.error(s::ask_too_long(ANCHOR_MAX_PAGES), window, cx);
        }
        // Thẻ cũ còn chữ chưa gửi hoặc đang chạy thì mở lại nó, không thay bằng thẻ mới
        let busy = |t: &TypedCard| t.card.read(cx).is_busy(cx);
        let busy = about.is_some() && self.cards.typed.as_ref().is_some_and(busy);
        if busy {
            self.error(s::QUESTION_UNFINISHED.into(), window, cx);
        }
        // Thẻ chưa gõ gì mà nói về một đoạn đã bỏ chọn thì không giữ
        let stale = |t: &TypedCard| t.about.is_some() && t.card.read(cx).is_blank(cx);
        if !busy && (about.is_some() || self.cards.typed.as_ref().is_none_or(stale)) {
            let (doc, models) = (self.doc, self.models.clone());
            let span = about.map(|a| a.ordered());
            let view = cx.weak_entity();
            let here = Rc::new(move |cx: &App| {
                let line = view.upgrade().map(|view| view.read(cx).reading_line());
                let line = line.unwrap_or(ViewAnchor::START);
                (line.page, line.y_frac as f32)
            });
            let card = cx.new(|cx| Card::typed(doc, span, here, models, window, cx));
            let events = cx.subscribe_in(&card, window, Self::card_event);
            self.cards.typed = Some(TypedCard {
                about: about.map(|at| self.about(at)),
                card,
                _events: events,
            });
        }
        self.selection = None;
        self.close_bars();
        self.keep_tab(cx);
        self.show_card(Open::Typed, window, cx);
    }

    /// Thẻ tự gõ đang mở.
    pub fn asking_typed(&self) -> bool {
        self.cards.open == Some(Open::Typed)
    }

    fn show_card(&mut self, open: Open, window: &mut Window, cx: &mut Context<Self>) {
        self.cards.open = Some(open);
        let Some((card, selection)) = self.cards.shown() else {
            return;
        };
        let card = card.clone();
        if let (Open::Pinned(_), Some(selection)) = (open, selection) {
            self.make_room(selection, cx);
        }
        card.update(cx, |card, cx| card.enter(window, cx));
        cx.notify();
    }

    /// Thẻ nằm dưới đoạn mà không đủ chỗ thì cuộn vừa đủ, đoạn nguồn vẫn phải thấy.
    fn make_room(&mut self, selection: Selection, cx: &mut Context<Self>) {
        let Some((passage, column)) = self.outline(selection) else {
            return;
        };
        let pane = self.pane();
        if let Spot::Below { top, .. } = spot(passage, column, pane) {
            let over = top + metrics::CARD_ROOM - pane.1;
            let most = passage.0 - metrics::CARD_SIDE_GAP;
            if over > 0.0 && most > 0.0 {
                self.glide_by(over.min(most).into(), cx);
            }
        }
    }

    fn pane(&self) -> (f32, f32) {
        let size = self.view.size;
        (f32::from(size.width), f32::from(size.height))
    }

    fn about(&self, at: Selection) -> About {
        let chars = self.chars(at.ordered().0.page);
        About {
            at,
            text: chars.map_or_else(String::new, |text| on_first_page(at, &text.chars)),
            lost: false,
        }
    }

    /// File có bản mới: các đoạn chờ được tìm lại trong chữ mới. Chữ người học đã viết trong thẻ thì giữ nguyên.
    pub(super) fn lose_passages(&mut self, cx: &mut Context<Self>) {
        for (about, card) in self.cards.about() {
            about.lost = true;
            card.update(cx, |card, _| card.move_to(None));
        }
    }

    /// Chữ của một trang vừa được đọc.
    pub(super) fn follow_passages(&mut self, page: PageIx, cx: &mut Context<Self>) {
        let Some(text) = self.texts.get(&page).and_then(PageChars::ready) else {
            return;
        };
        for (about, card) in self.cards.about() {
            if about.follow(page, &text.chars) {
                let span = about.place().map(Selection::ordered);
                card.update(cx, |card, _| card.move_to(span));
            }
        }
    }

    /// Bản mới có thể ngắn hơn: thẻ của trang không còn thì về trang cuối.
    pub(super) fn keep_passages_inside(&mut self) {
        let last = PageIx(self.page_count().saturating_sub(1));
        for (about, _) in self.cards.about() {
            if about.page() > last {
                let at = |ch| TextPos { page: last, ch };
                (about.at.anchor, about.at.head, about.lost) = (at(0), at(1), true);
            }
        }
    }

    fn card_event(
        &mut self,
        card: &Entity<Card>,
        event: &CardEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut about = self.cards.about();
        let selection = about.find_map(|(about, c)| (c == card).then(|| about.place()));
        let selection = selection.flatten();
        drop(about);
        match event {
            CardEvent::Fold => {
                self.fold_card(window, cx);
            }
            CardEvent::ToNote(said) => match selection {
                Some(at) => {
                    self.fold_card(window, cx);
                    self.to_note(at.ordered(), said.clone(), window, cx);
                }
                None => self.source_to_note(card, said.clone(), window, cx),
            },
            CardEvent::Show(source) => self.show_source(selection, source, cx),
            CardEvent::Pressed => self.models.enter_tab(self.tab.id, cx),
            // Chỉ khối trong ghi chú mới gửi
            CardEvent::Fix(_) | CardEvent::Leave => {}
            CardEvent::Open(at) => {
                self.fold_card(window, cx);
                self.open_source(*at, cx);
            }
            CardEvent::Go(at) => self.open_source(*at, cx),
        }
    }

    fn open_source(&self, at: SourceRef, cx: &mut Context<Self>) {
        let models = self.models.clone();
        cx.defer(move |cx| {
            let pdf = TabKind::Pdf(at.doc);
            models.open_page(pdf, Some(at.page), Target::Focused, cx);
        });
    }

    /// Thẻ không gắn với đoạn nào: trích câu gốc đầu tiên nó đã dẫn, không thì tên mục đầu tiên trong dàn ý. Trang
    /// của câu đó có thể chưa từng hiện, nên phải đọc chữ của trang trước.
    fn source_to_note(
        &mut self,
        card: &Entity<Card>,
        said: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let quote = card.read(cx).turn().first_quote(self.doc);
        let Some((page, quote)) = quote.filter(|(page, _)| page.0 < self.page_count()) else {
            return self.not_found(&said, window, cx);
        };
        let text = self.source.text(self.doc, page, cx);
        cx.spawn_in(window, async move |this, cx| {
            let text = text.await.ok().flatten();
            let place = text.and_then(|text| find_quote(&text.chars, &quote, 0));
            let to_note = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                let Some(place) = place else {
                    return this.not_found(&said, window, cx);
                };
                let at = |ch| TextPos { page, ch };
                this.fold_card(window, cx);
                this.to_note((at(place.start), at(place.end)), said, window, cx);
            };
            this.update_in(cx, to_note).ok();
        })
        .detach();
    }

    /// Không có gì để trích. Lời của người học, nếu có, vẫn nằm trong thẻ đang mở.
    fn not_found(&mut self, said: &str, window: &mut Window, cx: &mut Context<Self>) {
        if said.is_empty() {
            self.fold_card(window, cx);
            self.models.dispatch(OpenCompanion(self.doc), window, cx);
        } else {
            self.error(s::PASSAGE_GONE.into(), window, cx);
        }
    }

    /// `false`: không có thẻ nào đang mở.
    pub(super) fn fold_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.models.ai.read(cx).shown() || self.cards.open.take().is_none() {
            return false;
        }
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }

    /// Dữ liệu AI của file vừa bị xóa: các thẻ cũ đi theo, trừ thẻ còn chữ chưa gửi hoặc đang chờ AI.
    pub(super) fn drop_cards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let live = |card: &Entity<Card>| card.read(cx).is_unfinished(window, cx);
        let open = self.card().cloned();
        self.cards.list.retain(|p| live(&p.card));
        self.cards.typed.take_if(|t| !live(&t.card));
        let typed = self.cards.typed.as_ref().map(|t| &t.card);
        self.cards.open = open.as_ref().and_then(|open| {
            let pinned = self.cards.list.iter().position(|p| p.card == *open);
            let typed = (typed == Some(open)).then_some(Open::Typed);
            pinned.map(Open::Pinned).or(typed)
        });
        let held = |c: Entity<Card>| c.focus_handle(cx).contains_focused(window, cx);
        if self.cards.open.is_none() && open.is_some_and(held) {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    fn show_source(
        &mut self,
        selection: Option<Selection>,
        source: &Cited,
        cx: &mut Context<Self>,
    ) {
        let at = *source.source();
        let quote = if at.doc == self.doc {
            self.locate(selection, source)
        } else {
            None
        };
        let models = self.models.clone();
        // Khung mở tab có thể cần đọc chính view này
        cx.defer(move |cx| {
            match quote {
                Some(q) => models.open_passage(at.doc, q.ordered(), Target::Focused, cx),
                None => models.open_page(TabKind::Pdf(at.doc), Some(at.page), Target::Focused, cx),
            };
        });
    }

    /// Chỗ của một câu gốc trên trang của file này.
    fn locate(&self, selection: Option<Selection>, source: &Cited) -> Option<Selection> {
        let page = source.source().page;
        let start = selection.map(|s| s.ordered().0).filter(|s| s.page == page);
        quote_in(self.chars(page)?, source, start.map_or(0, |s| s.ch))
    }

    /// Nền của các câu mà thẻ đang mở nói tới; chưa có câu nào thì là chính đoạn được hỏi.
    pub(super) fn card_marks(
        &self,
        rects: impl Fn(Selection) -> Vec<Bounds<Pixels>>,
        page: PageIx,
        t: &Theme,
        cx: &App,
    ) -> Vec<(Bounds<Pixels>, Hsla)> {
        let ai = self.models.ai.read(cx).shown();
        let Some((card, selection)) = self.cards.shown().filter(|_| ai) else {
            return Vec::new();
        };
        let card = card.read(cx);
        let sources = card.turn().sources();
        let here = |c: &&&Cited| c.source().doc == self.doc && c.source().page == page;
        let quotes = (sources.iter().filter(here))
            .filter_map(|c| self.locate(selection, c))
            .collect::<Vec<_>>();
        if sources.is_empty() {
            let whole = selection.into_iter().flat_map(rects);
            return whole.map(|b| (b, t.accent_soft)).collect();
        }
        let mut marks = Vec::new();
        for line in quotes.into_iter().flat_map(rects) {
            let mut under = line;
            under.origin.y = line.bottom() - px(metrics::FOCUS_UNDER);
            under.size.height = px(metrics::FOCUS_UNDER);
            marks.extend([(line, t.accent_soft), (under, t.accent)]);
        }
        marks
    }

    /// Đỉnh và đáy của đoạn, mép trái và phải của cột chữ chứa nó, tính từ góc pane.
    fn outline(&self, selection: Selection) -> Option<((f32, f32), (f32, f32))> {
        let [first, last] = self.ends(selection)?;
        let page = selection.ordered().0.page;
        let whole = self.page_bounds(page)?;
        let (left, right) = column(self.chars(page)?, selection, page)?;
        let x = |v: f32| f32::from(whole.origin.x - self.view.origin.x + whole.size.width * v);
        Some((
            (f32::from(first.top()), f32::from(last.bottom())),
            (x(left), x(right)),
        ))
    }

    /// Thẻ đang mở, ngoặc ở lề, và chấm của các thẻ đã thu. Chấm nhường chỗ cho dấu đã có ở lề.
    pub(super) fn card_layer(
        &self,
        taken: &mut Vec<(f32, f32)>,
        stops: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !self.models.ai.read(cx).shown() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let (accent, pane) = (theme(cx).accent, self.pane());
        let bracket = |(passage, column): ((f32, f32), (f32, f32))| {
            div()
                .absolute()
                .left(px((column.0 - metrics::BRACKET_GAP).max(0.0)))
                .top(px(passage.0))
                .h(px(passage.1 - passage.0))
                .w(px(metrics::BRACKET_W))
                .rounded_l(px(space::S2))
                .border_2()
                .border_r_0()
                .border_color(accent)
                .into_any_element()
        };
        if let Some(typed) = self.cards.typed.as_ref().filter(|_| self.asking_typed()) {
            let about = typed.about.as_ref().and_then(About::place);
            let outline = about.and_then(|about| self.outline(about));
            out.extend(outline.map(bracket));
            out.push(place(Spot::Corner, pane, typed.card.clone()));
        }
        for (at, pinned) in self.cards.list.iter().enumerate() {
            let outline = pinned.about.place().and_then(|at| self.outline(at));
            if self.cards.open == Some(Open::Pinned(at)) {
                out.extend(outline.map(bracket));
                // Đoạn đã ra khỏi vùng trang còn giữ chữ: thẻ vẫn phải thấy được
                let spot = outline.map_or(Spot::Docked, |(p, c)| spot(p, c, pane));
                out.push(place(spot, pane, pinned.card.clone()));
            } else if let Some((left, middle)) = self.beside(pinned.about.at) {
                out.push(self.dot(at, (left, free_top(taken, (left, middle))), stops, cx));
            }
        }
        out
    }

    fn dot(
        &self,
        at: usize,
        (left, top): (f32, f32),
        stops: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        let kind = self.cards.list[at].card.read(cx).kind();
        let (hover, ring) = (t.bg_hover, t.focus_ring());
        div()
            .id(("card-dot", at))
            .test_support()
            .role(Role::Button)
            .aria_label(kind.label())
            .tab_index(0)
            .tab_stop(stops)
            .absolute()
            .left(px(left))
            .top(px(top))
            .size(px(size::HIT_MIN))
            .h_row()
            .justify_center()
            .rounded(px(radius::DIALOG))
            .border_1()
            .border_color(t.border_control)
            .bg(t.bg_raised)
            .hover(move |d| d.bg(hover))
            .focus_visible(move |d| d.shadow(ring))
            .child(icon(kind.icon(), metrics::ICON_SM, t.accent))
            .tooltip(Tip::build(kind.label(), None))
            .block_mouse_except_scroll()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |v, _, window, cx| {
                cx.stop_propagation();
                v.models.enter_tab(v.tab.id, cx);
                v.show_card(Open::Pinned(at), window, cx)
            }))
            .into_any_element()
    }
}

pub(super) fn too_long(selection: Selection) -> bool {
    let (start, end) = selection.ordered();
    end.page.0 - start.page.0 >= ANCHOR_MAX_PAGES
}

/// Khung chứa thẻ. Thẻ cao tới đâu thì khung tự co, không phải đo trước.
fn place(spot: Spot, pane: (f32, f32), card: Entity<Card>) -> AnyElement {
    let gap = metrics::CARD_SIDE_GAP;
    let frame = div().absolute().v_stack();
    let card = div().flex_none().v_stack().max_h_full().child(card);
    match spot {
        Spot::Beside { left, top, width } => frame
            .left(px(left))
            .top(px(gap))
            .bottom(px(gap))
            .w(px(width))
            .child(div().h(px((top - gap).max(0.0))).flex_shrink(1.0))
            .child(card),
        Spot::Below { left, top, width } => frame
            .left(px(left))
            .top(px(top))
            .h(px((pane.1 - gap - top).max(metrics::CARD_ROOM)))
            .w(px(width))
            .child(card),
        Spot::Docked => frame
            .left(px(gap))
            .right(px(gap))
            .bottom(px(gap))
            .h(px(pane.1 / 2.0))
            .justify_end()
            .items_end()
            .child(card.w_full().max_w(px(size::AI_CARD.max(pane.0 / 2.0)))),
        Spot::Corner => frame
            .left(px(space::S8))
            .bottom(px(space::S8))
            .h(px((pane.1 - 2.0 * space::S8).max(0.0)))
            .w(px(size::AI_CARD.min(pane.0 - 2.0 * space::S8)))
            .justify_end()
            .child(card),
    }
    .into_any_element()
}

/// Mép trái và phải của cột chữ chứa đoạn, theo tỉ lệ bề rộng trang.
fn column(text: &PageText, selection: Selection, page: PageIx) -> Option<(f32, f32)> {
    let len = text.chars.len() as u32;
    let own = line_rects(text, selection.on_page(page, len)?);
    let around = |lines: &[[f32; 4]]| {
        let left = lines.iter().map(|r| r[0]).reduce(f32::min)?;
        Some((left, lines.iter().map(|r| r[2]).reduce(f32::max)?))
    };
    let (left, right) = around(&own)?;
    let mut lines = line_rects(text, 0..len);
    lines.retain(|r| r[0] < right && r[2] > left);
    around(&lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_never_cover_the_passage() {
        let pane = (1184.0, 800.0);
        // Lề phải đủ rộng: thẻ ở bên phải cột chữ
        let beside = spot((200.0, 260.0), (350.0, 830.0), pane);
        assert_eq!(
            beside,
            Spot::Beside {
                left: 842.0,
                top: 200.0,
                width: 330.0
            }
        );
        // Lề hẹp: dưới đoạn, mép phải thẳng mép cột
        let below = spot((200.0, 260.0), (100.0, 580.0), (650.0, 800.0));
        assert_eq!(
            below,
            Spot::Below {
                left: 220.0,
                top: 270.0,
                width: 360.0
            }
        );
        // Cột của PDF hai cột hẹp hơn thẻ
        let narrow = spot((200.0, 260.0), (60.0, 300.0), (600.0, 800.0));
        assert_eq!(
            narrow,
            Spot::Below {
                left: 20.0,
                top: 270.0,
                width: 280.0
            }
        );
        assert_eq!(
            spot((200.0, 260.0), (40.0, 400.0), (440.0, 800.0)),
            Spot::Docked
        );
        // Đoạn cao gần bằng pane
        let tall = spot((10.0, 700.0), (100.0, 580.0), (650.0, 800.0));
        assert_eq!(tall, Spot::Docked);
    }

    #[test]
    fn a_card_follows_its_passage() {
        let page = |s: &str| s.chars().collect::<Vec<_>>();
        let at = |page, ch| TextPos {
            page: PageIx(page),
            ch,
        };
        let mut about = About {
            at: Selection {
                anchor: at(2, 4),
                head: at(2, 11),
            },
            text: "Hai câu".into(),
            lost: false,
        };
        // Trang khác, hoặc chữ vẫn ở chỗ cũ
        assert!(!about.follow(PageIx(1), &page("khác hẳn")));
        assert!(!about.follow(PageIx(2), &page("Một Hai câu ở đây")));
        assert!(about.follow(PageIx(2), &page("Thêm vào. Một Hai\ncâu ở đây")));
        let place = about.place().unwrap().ordered();
        assert_eq!((place.0.ch, place.1.ch), (14, 21));
        assert!(about.follow(PageIx(2), &page("bỏ rồi")));
        assert_eq!(about.place(), None);
        assert!(!about.follow(PageIx(2), &page("vẫn không có")));
        assert!(about.follow(PageIx(2), &page("Hai câu")));
        assert!(about.place().is_some());
    }

    #[test]
    fn quotes_are_found_across_line_breaks() {
        let page: Vec<char> = "Một câu.\nHai  câu\nở đây. Một câu.".chars().collect();
        let find = |quote, near| find_quote(&page, quote, near);
        assert_eq!(find("Hai câu ở đây.", 0), Some(9..24));
        assert_eq!(find("Một câu.", 0), Some(0..8));
        // Bôi đen giữa câu thì vẫn là câu đó, không phải lần lặp phía sau
        assert_eq!(find("Một câu.", 4), Some(0..8));
        assert_eq!(find("Một câu.", 20), Some(25..33));
        assert_eq!(find("Hai câu", 20), Some(9..17));
        assert_eq!((find("Ba câu", 0), find("", 0)), (None, None));
        assert_eq!(find_quote(&[], "a", 0), None);
    }
}
