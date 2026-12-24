//! Kiểm tra ý hiểu ngay dưới đoạn vừa viết (docs/ui/ai.md mục 4). Khối này vẽ vào khoảng trống mà trình soạn chừa
//! ra dưới đoạn văn: không nằm trong file, không vào Undo, không tính số từ.

use super::{Load, NoteView, edits};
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
    /// `false`: đã thu, kết quả vẫn giữ.
    open: bool,
    /// Chiều cao của khối ở lần vẽ trước.
    height: Pixels,
    _events: [Subscription; 2],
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
                .is_some_and(|own| !self.shown().is_some_and(|c| c.at.start == own.at.start))
    }

    fn shown(&self) -> Option<&Check> {
        self.check.as_ref().filter(|c| c.open)
    }

    pub(super) fn check_here(
        &mut self,
        _: &NoteCheck,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(check) = self.shown()
            && check.card.focus_handle(cx).contains_focused(window, cx)
        {
            let card = check.card.clone();
            return card.update(cx, |card, cx| card.check_words(window, cx));
        }
        let editor = self.editor.read(cx);
        // Đang ghép dấu thì phím này là của bộ gõ
        if editor.is_composing() {
            return;
        }
        let own = edits::own_words(editor.text(), editor.cursor());
        let Some(own) = own.filter(|_| self.can_check(cx)) else {
            return cx.propagate();
        };
        if let Some(check) = self.check.as_mut().filter(|c| c.at.start == own.at.start) {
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
        let card = cx.new(|cx| Card::in_note(doc, span, words, models, window, cx));
        let events = [
            cx.observe(&card, |this, _, cx| this.place_check(cx)),
            cx.subscribe_in(&card, window, |this, _, event, window, cx| {
                this.check_event(event, window, cx)
            }),
        ];
        self.check = Some(Check {
            card,
            link,
            at: own.at,
            text,
            open: true,
            height: px(0.0),
            _events: events,
        });
        self.place_check(cx);
        self.show_check = true;
    }

    /// `false`: không có khối nào đang mở.
    pub(super) fn fold_check(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(check) = self.check.as_mut().filter(|c| c.open) else {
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
            CardEvent::ToNote(_) | CardEvent::Open(_) => {}
        }
    }

    /// Chữ của ghi chú vừa đổi: khối đi theo đoạn văn của nó. Đoạn văn rời khỏi trích dẫn thì bỏ khối.
    pub(super) fn follow_check(&mut self, text: &Arc<str>, cx: &mut Context<Self>) {
        let Some(check) = &mut self.check else { return };
        let (range, with) = edits::patch(&check.text, text);
        let mut at = edits::follow(check.at.start, &range, with.len());
        // Thêm dòng trống ngay trước đoạn văn: đoạn văn bị đẩy xuống
        if range.is_empty() && range.start == at && with.trim().is_empty() {
            at += with.len();
        }
        let same = |link: &LinkTarget| *link == check.link;
        let own = edits::own_words(text, at).filter(|own| same(&own.source.target));
        let blank = || {
            let above = edits::source_above(text, at).filter(|l| same(&l.target));
            above.filter(|_| edits::on_blank_line(text, at))
        };
        let at = match own {
            Some(own) => own.at,
            None if blank().is_some() => at..at,
            None => {
                self.check = None;
                return self.place_check(cx);
            }
        };
        (check.at, check.text) = (at, text.clone());
        let words = text[check.at.clone()].to_owned();
        (check.card).update(cx, |card, cx| card.set_words(&words, cx));
        self.place_check(cx);
    }

    /// Chừa chỗ cho khối, và gạch chân cụm lệch trong đoạn văn.
    pub(super) fn place_check(&mut self, cx: &mut Context<Self>) {
        let ai = self.models.ai.read(cx).shown();
        let shown = self.shown().filter(|_| ai);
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
        let caret = self.caret;
        if let Some(check) = &mut self.check {
            let grew = height > check.height;
            check.height = height;
            // Đang chờ ở đoạn văn thì kéo phần vừa hiện vào vùng nhìn; đang viết chỗ khác thì để yên
            if grew && (check.at.start..=check.at.end).contains(&caret) {
                self.show_check = true;
            }
            self.place_check(cx);
        }
    }

    /// Cuộn vừa đủ để thấy khối, nhưng không đẩy dòng có con trỏ ra khỏi vùng nhìn.
    pub(super) fn scroll_to_check(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let Some((check, top)) = self.shown().zip(editor.gap_top()) else {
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
        let check = self.shown().filter(|_| self.models.ai.read(cx).shown())?;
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
            window.with_content_mask(mask.clone(), |window| {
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
