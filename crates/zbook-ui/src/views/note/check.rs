//! Kiểm tra ý hiểu ngay dưới đoạn vừa viết (docs/ui/ai.md mục 4). Khối này vẽ vào khoảng trống mà trình soạn chừa
//! ra dưới đoạn văn: không nằm trong file, không vào Undo, không tính số từ.

use super::edits::{self, OwnWords};
use super::{Load, NoteView};
use crate::actions::{NoteCheck, OpenQuoteSource, ShowError};
use crate::service::{ItemId, QuoteSource};
use crate::strings as s;
use crate::theme::metrics;
use crate::views::ai::{Card, CardEvent};
use gpui::{
    AnyElement, App, AppContext, AvailableSpace, Bounds, ContentMask, Context, Element, Entity,
    Focusable, IntoElement, Pixels, Styled, Subscription, Window, canvas, point, px, size,
};
use std::ops::Range;
use std::sync::Arc;
use zbook_core::anchor::LinkTarget;
use zorite_editor::Diagnostic;

pub(super) struct Check {
    card: Entity<Card>,
    /// Trích dẫn ở trên đoạn văn.
    link: LinkTarget,
    /// Đoạn văn trong ghi chú, tính theo `text`. Đang xóa trắng để viết lại thì là khoảng rỗng.
    at: Range<usize>,
    text: Arc<str>,
    /// Chữ của đoạn văn lúc còn đủ: xóa dần thì giữ bản trước khi xóa, để Undo còn nhận ra nó.
    words: String,
    /// Không còn đoạn văn nào dưới trích dẫn đó. Khối ẩn đi, đoạn văn trở lại (Undo) thì hiện lại.
    lost: bool,
    /// `false`: đã thu, kết quả vẫn giữ.
    open: bool,
    /// Chiều cao của khối ở lần vẽ trước.
    height: Pixels,
    _events: [Subscription; 2],
}

impl Check {
    fn is_at(&self, own: &OwnWords) -> bool {
        !self.lost && self.at.start == own.at.start
    }

    /// Chỗ của đoạn văn trong `text`, sau một lần đổi chữ.
    fn find(&self, text: &str) -> Option<Range<usize>> {
        let (cut, with) = edits::patch(&self.text, text);
        let was = &self.at;
        let inside = |at: usize| at.clamp(was.start, was.end);
        // Phần của đoạn văn mà lần đổi này không đụng tới
        let left = was.len() - (inside(cut.end) - inside(cut.start));
        let outside = cut.start < was.start || cut.end > was.end;
        let gone = outside && left * 4 < was.len();
        if !self.lost && !gone {
            let mut at = edits::follow(was.start, &cut, with.len());
            if left > 0 {
                // Dòng trống ngay trước đoạn văn không phải là đoạn văn đã xóa trắng
                at += text[at..].len() - text[at..].trim_start().len();
            }
            if let Some(own) = edits::own_words(text, at).filter(|o| o.source.target == self.link) {
                return Some(own.at);
            }
            let above = edits::source_above(text, at).filter(|l| l.target == self.link);
            if above.is_some() && edits::on_blank_line(text, at) {
                return Some(at..at);
            }
        }
        if self.lost && !text.contains(&self.words) {
            return None;
        }
        // Undo, hoặc bản mới trên đĩa đổi chữ ở cả trên lẫn dưới: tìm đúng những chữ đó
        let old = edits::paragraphs_under(&self.text, &self.link);
        let mut new = edits::paragraphs_under(text, &self.link);
        let above = old.iter().take_while(|r| r.start < was.start);
        let above: Vec<&str> = above.map(|r| &self.text[r.clone()]).collect();
        for words in [&self.text[was.clone()], &*self.words] {
            let same = |r: &&Range<usize>| !words.is_empty() && text[(*r).clone()] == *words;
            let same: Vec<_> = new.iter().filter(same).collect();
            let nth = above.iter().filter(|w| **w == words).count();
            if let Some(at) = same.get(nth).or(same.last()) {
                return Some((*at).clone());
            }
        }
        // Chính đoạn văn cũng đổi trong bản mới: vẫn là đoạn thứ mấy dưới trích dẫn đó
        let replaced = !self.lost && !was.is_empty() && !with.trim().is_empty();
        let nth = above.len();
        (replaced && old.len() == new.len() && nth < new.len()).then(|| new.swap_remove(nth))
    }
}

impl NoteView {
    fn can_check(&self, cx: &App) -> bool {
        matches!(self.load, Load::Ready)
            && self.compare.is_none()
            && self.models.ai.read(cx).shown()
    }

    /// Con trỏ ở đoạn có thể kiểm tra, và khối của đoạn đó chưa mở.
    pub(super) fn offers_check(&self, cx: &App) -> bool {
        let editor = self.editor.read(cx);
        self.can_check(cx)
            && edits::own_words(editor.text(), editor.cursor())
                .is_some_and(|own| !self.shown(cx).is_some_and(|c| c.is_at(&own)))
    }

    fn shown(&self, cx: &App) -> Option<&Check> {
        let ai = self.models.ai.read(cx).shown();
        (self.check.as_ref())
            .filter(|c| c.open && (ai && !c.lost || c.card.read(cx).is_disputing()))
    }

    pub(super) fn types_reason(&self, window: &Window, cx: &App) -> bool {
        self.shown(cx)
            .is_some_and(|c| c.card.read(cx).types_reason(window, cx))
    }

    /// Nút ở thanh dưới. Bấm nút lấy mất bàn phím, nên trả lại cho người đang viết dở.
    pub(super) fn check_clicked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.finish_composing(cx);
            editor.focus(window, cx);
        });
        self.check_here(&NoteCheck, window, cx);
    }

    pub(super) fn check_here(
        &mut self,
        _: &NoteCheck,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(check) = self.shown(cx)
            && check.card.focus_handle(cx).contains_focused(window, cx)
        {
            let card = check.card.clone();
            return card.update(cx, |card, cx| card.check_words(window, cx));
        }
        let editor = self.editor.read(cx);
        let own = edits::own_words(editor.text(), editor.cursor());
        let Some(own) = own.filter(|_| self.can_check(cx)) else {
            return cx.propagate();
        };
        // Đang ghép dấu thì phím này là của bộ gõ
        if editor.is_composing() {
            return;
        }
        if let Some(check) = self.check.as_mut().filter(|c| c.is_at(&own)) {
            check.open = true;
            let card = check.card.clone();
            card.update(cx, |card, cx| card.check_words(window, cx));
            self.place_check(cx);
            self.show_check = true;
            return;
        }
        let (at, link, quote) = (own.at.start, own.source.target, own.source.quote);
        let source = self.models.service.quote_source(link, quote, cx);
        self.finding = Some(cx.spawn_in(window, async move |this, cx| {
            let source = source.await;
            this.update_in(cx, |this, window, cx| {
                this.finding = None;
                this.open_check(at, link, source, window, cx);
            })
            .ok();
        }));
    }

    fn open_check(
        &mut self,
        at: usize,
        link: LinkTarget,
        source: anyhow::Result<Option<QuoteSource>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = self.check.as_mut()
            && old.card.read(cx).has_reason(window, cx)
        {
            old.open = true;
            self.place_check(cx);
            let why = ShowError(s::REASON_UNFINISHED.into());
            return self.models.dispatch(why, window, cx);
        }
        let library = self.models.library.read(cx);
        let source = match source {
            Ok(source) => source.filter(|s| library.has(ItemId::Pdf(s.doc))),
            Err(error) => {
                let why = ShowError(error.to_string());
                return self.models.dispatch(why, window, cx);
            }
        };
        let found = source.map(|s| (s.doc, s.passage));
        let Some((doc, Some(span))) = found else {
            let why = match found {
                Some(_) => s::QUOTE_LOST,
                None => s::QUOTE_NO_SOURCE,
            };
            return self.models.dispatch(ShowError(why.into()), window, cx);
        };
        // Chữ có thể vừa đổi trong lúc tìm
        let text: Arc<str> = self.editor.read(cx).text().into();
        let own = text.get(..at).and_then(|_| edits::own_words(&text, at));
        let Some(own) = own.filter(|own| own.source.target == link) else {
            return;
        };
        let (words, models) = (text[own.at.clone()].to_owned(), self.models.clone());
        let said = (self.note, words.clone());
        let card = cx.new(|cx| Card::in_note((doc, span), said, models, window, cx));
        let events = [
            cx.observe(&card, |this, _, cx| this.place_check(cx)),
            cx.subscribe_in(&card, window, |this, _, event, window, cx| {
                this.check_event(event, window, cx)
            }),
        ];
        // Gạch chân của khối cũ
        (self.editor).update(cx, |editor, cx| editor.set_diagnostics(Vec::new(), cx));
        self.check = Some(Check {
            card,
            link,
            at: own.at,
            text,
            words,
            lost: false,
            open: true,
            height: px(0.0),
            _events: events,
        });
        self.place_check(cx);
        self.show_check = true;
    }

    /// Khối đang nằm trong vùng nhìn, hoặc đang giữ bàn phím.
    fn sees_check(&self, window: &Window, cx: &App) -> bool {
        let Some(check) = self.shown(cx).filter(|_| self.compare.is_none()) else {
            return false;
        };
        let view = self.scroll.bounds();
        let top = self.editor.read(cx).gap_top();
        top.is_some_and(|top| top < view.bottom() && top + check.height > view.top())
            || check.card.focus_handle(cx).contains_focused(window, cx)
    }

    /// `false`: không thấy khối nào để thu.
    pub(super) fn fold_check(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let seen = self.sees_check(window, cx);
        let Some(check) = self.check.as_mut().filter(|_| seen) else {
            return false;
        };
        check.open = false;
        self.place_check(cx);
        window.focus(&self.editor.focus_handle(cx), cx);
        true
    }

    fn check_event(&mut self, event: &CardEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(check) = &mut self.check else { return };
        match event {
            CardEvent::Fold => {
                self.fold_check(window, cx);
            }
            CardEvent::Pressed => self.models.enter_tab(self.tab.id, cx),
            CardEvent::Leave => window.focus(&self.editor.focus_handle(cx), cx),
            CardEvent::Fix(wrong) => {
                let at = check.at.clone();
                // Đoạn văn đã đổi thì chỗ lệch cũ không còn đúng
                let wrong = wrong.clone().filter(|_| {
                    let same = check.card.read(cx).wrong_words();
                    same.is_some()
                });
                self.editor.update(cx, |editor, cx| {
                    editor.focus(window, cx);
                    match wrong {
                        Some(w) => editor.set_selection(at.start + w.start..at.start + w.end, cx),
                        None => editor.set_cursor(at.end, cx),
                    }
                });
            }
            CardEvent::Show(source) => {
                let show = OpenQuoteSource {
                    from: self.tab.id,
                    link: LinkTarget {
                        // Không phải bản chữ nào: tìm đúng câu này trong đoạn, thay vì cả đoạn đã trích
                        text_rev: u32::MAX,
                        ..check.link
                    },
                    quote: source.text().to_owned(),
                };
                self.models.dispatch(show, window, cx);
            }
            // Của thẻ cạnh trang PDF
            CardEvent::ToNote(_) | CardEvent::Open(_) | CardEvent::Go(_) => {}
        }
    }

    /// Chữ của ghi chú vừa đổi: khối đi theo đoạn văn của nó.
    pub(super) fn follow_check(&mut self, text: &Arc<str>, cx: &mut Context<Self>) {
        let Some(check) = &mut self.check else { return };
        let at = check.find(text);
        check.lost = at.is_none();
        // Không thấy đoạn văn mà đang gõ lý do: khối ở yên chỗ gần nhất tới khi gõ xong
        check.at = at.unwrap_or_else(|| {
            let (range, with) = edits::patch(&check.text, text);
            let near = edits::follow(check.at.start, &range, with.len());
            near..near
        });
        check.text = text.clone();
        let words = &text[check.at.clone()];
        if !check.lost && !check.words.contains(words) {
            check.words = words.to_owned();
        }
        (check.card).update(cx, |card, cx| card.set_words(words, cx));
        self.place_check(cx);
    }

    /// Chừa chỗ cho khối, và gạch chân cụm lệch trong đoạn văn.
    pub(super) fn place_check(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        let gap = shown.map(|c| (c.at.end, c.height + px(metrics::CHECK_GAP * 2.0)));
        let marks: Option<Vec<Range<usize>>> = match shown {
            None => Some(Vec::new()),
            Some(check) => {
                // Đang sửa thì để trình soạn tự dời: nó bỏ gạch chân ở chỗ vừa sửa
                let wrong = check.card.read(cx).wrong_words();
                let at = check.at.start;
                let here = |w: Range<usize>| at + w.start..at + w.end;
                wrong.map(|wrong| wrong.into_iter().map(here).collect())
            }
        };
        self.editor.update(cx, |editor, cx| {
            editor.set_gap(gap, cx);
            // Đặt lại thì cả ghi chú phải xếp chữ lại, nên chỉ làm khi thật sự khác
            let now = editor.diagnostics().iter().map(|d| &d.range);
            if let Some(marks) = marks.filter(|marks| !now.eq(marks)) {
                let marks = marks.into_iter().map(|range| Diagnostic { range });
                editor.set_diagnostics(marks.collect(), cx);
            }
        });
        cx.notify();
    }

    fn resize_check(&mut self, height: Pixels, cx: &mut Context<Self>) {
        let view = self.scroll.bounds();
        let caret = self.editor.read(cx).caret_screen_bounds();
        let sees_caret = caret.is_some_and(|c| c.bottom() > view.top() && c.top() < view.bottom());
        if let Some(check) = &mut self.check {
            let grew = height > check.height;
            check.height = height;
            // Đang chờ ở đoạn văn thì kéo phần vừa hiện vào vùng nhìn; đang viết hay xem chỗ khác thì để yên
            let here = (check.at.start..=check.at.end).contains(&self.caret);
            self.show_check |= grew && here && sees_caret;
            self.place_check(cx);
        }
    }

    /// Cuộn vừa đủ để thấy khối, nhưng không đẩy dòng có con trỏ ra khỏi vùng nhìn.
    pub(super) fn scroll_to_check(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let Some((check, top)) = self.shown(cx).zip(editor.gap_top()) else {
            return;
        };
        let view = self.scroll.bounds();
        let pad = px(metrics::CHECK_GAP);
        let over = top + check.height + pad * 2.0 - view.bottom();
        let caret = editor.caret_screen_bounds().map_or(top, |c| c.top());
        let room = caret - view.top() - pad;
        let by = over.min(room);
        if by > px(0.0) {
            self.scroll_by(-by, cx);
        }
    }

    /// Khối, đặt vào khoảng trống mà trình soạn vừa chừa ra trong cùng khung hình.
    pub(super) fn check_layer(&self, cx: &Context<Self>) -> Option<impl Element + use<>> {
        let check = self.shown(cx)?;
        let (card, height) = (check.card.clone(), check.height);
        let (view, editor) = (cx.weak_entity(), self.editor.clone());
        let prepaint = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let top = editor.read(cx).gap_top()? + px(metrics::CHECK_GAP);
            let (left, width) = (bounds.left(), bounds.size.width);
            card.update(cx, |card, _| card.set_width(width.into()));
            let mut block = card.into_any_element();
            let space = size(AvailableSpace::Definite(width), AvailableSpace::MaxContent);
            let now = block.layout_as_root(space, window, cx).height;
            let settled = (now - height).abs() < px(0.5);
            if !settled {
                window.defer(cx, move |_, cx| {
                    view.update(cx, |this, cx| this.resize_check(now, cx)).ok();
                });
            }
            // Khoảng trống chưa kịp theo chiều cao mới: khung hình này chưa vẽ đè lên chữ bên dưới
            let mask = (!settled).then(|| ContentMask {
                bounds: Bounds::new(point(left, top), size(width, height)),
            });
            window.with_content_mask(mask, |window| {
                block.prepaint_at(point(left, top), window, cx);
            });
            Some((block, mask))
        };
        let paint = |_, ready: Option<(AnyElement, _)>, window: &mut Window, cx: &mut App| {
            if let Some((mut block, mask)) = ready {
                window.with_content_mask(mask, |window| block.paint(window, cx));
            }
        };
        Some(canvas(prepaint, paint).absolute().size_full())
    }
}
