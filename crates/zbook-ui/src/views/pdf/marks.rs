//! Chọn chữ và highlight trong [`PdfView`] (PDF-04, PDF-07, PDF-08).

use super::cards::too_long;
use super::source::PageText;
use super::{
    PageChars, PdfView, Selection, contains, hit, line_at, line_rects, selected_text, word_at,
};
use crate::actions::{Cancel, QuotePassage, ShowError, UndoLast};
use crate::model::drag::{Dropped, Source};
use crate::service::PaperTheme;
use crate::strings as s;
use crate::theme::{Theme, metrics, theme, tokens};
use gpui::{
    App, Bounds, ClipboardItem, Context, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, SharedString, Window, point, px,
};
use std::collections::HashMap;
use std::ops::Range;
use std::time::Duration;
use zbook_core::PageIx;
use zbook_core::anchor::TextPos;
use zbook_core::tuning::ANCHOR_MAX_PAGES;

/// Câu "đang nhận dạng chữ" hiện bao lâu.
const NOTICE: Duration = Duration::from_millis(1800);
/// Kéo chọn ra ngoài mép: mỗi giây cuộn bấy nhiêu lần quãng con trỏ vượt mép.
const EDGE_SPEED: f64 = 8.0;

impl PdfView {
    pub(super) fn chars(&self, page: PageIx) -> Option<&PageText> {
        self.texts.get(&page)?.ready()
    }

    /// Nền của highlight và vùng chọn trên một trang.
    pub(super) fn marks(
        &self,
        page: PageIx,
        whole: Bounds<Pixels>,
        paper: PaperTheme,
        cx: &App,
    ) -> Vec<(Bounds<Pixels>, Hsla)> {
        let colors = theme(cx);
        let Some(text) = self.chars(page) else {
            return Vec::new();
        };
        let len = text.chars.len() as u32;
        let rects = |selection: Selection| {
            selection
                .on_page(page, len)
                .map(|range| line_rects(text, range))
                .unwrap_or_default()
                .into_iter()
                .map(move |r| {
                    let mut b = on_page(r, whole);
                    b.origin.y -= px(metrics::MARK_PAD);
                    b.size.height += px(metrics::MARK_PAD * 2.0);
                    b
                })
                .collect::<Vec<_>>()
        };
        let paint = |selection, color: Hsla| rects(selection).into_iter().map(move |b| (b, color));
        let selected = colors.accent.opacity(if colors.dark { 0.32 } else { 0.25 });
        let highlights = self.highlights.read(cx).list().iter();
        (self.flash_marks(rects, paper, colors).into_iter())
            .chain(
                highlights.flat_map(|h| paint(h.into(), highlight_color(h.color, paper, colors))),
            )
            .chain(self.match_marks(page, rects, paper, colors))
            .chain(self.card_marks(rects, page, colors, cx))
            .chain(self.voice_marks(page, rects, colors.accent, cx))
            .chain(self.selection.into_iter().flat_map(|s| paint(s, selected)))
            .collect()
    }

    /// Trang dưới con trỏ, và vị trí trong trang theo tỉ lệ. Ngoài trang thì kẹp về mép.
    fn place(&self, at: Point<Pixels>) -> Option<(PageIx, [f32; 2], Bounds<Pixels>)> {
        let scroll = self.pages.offset(self.center) - self.height() / 2.0;
        let y = scroll + f64::from(f32::from(at.y - self.view.origin.y));
        let page = self.pages.anchor(y).page;
        let whole = self.page_bounds(page)?;
        let unit = |v: Pixels, from: Pixels, len: Pixels| {
            (f32::from(v - from) / f32::from(len).max(1.0)).clamp(0.0, 1.0)
        };
        let x = unit(at.x, whole.origin.x, whole.size.width);
        let y = unit(at.y, whole.origin.y, whole.size.height);
        Some((page, [x, y], whole))
    }

    /// Khe chữ gần con trỏ nhất.
    fn position_at(&self, at: Point<Pixels>) -> Option<TextPos> {
        let (page, at, whole) = self.place(at)?;
        let aspect = f32::from(whole.size.width) / f32::from(whole.size.height).max(1.0);
        let ch = hit(self.chars(page)?, at, aspect)?;
        Some(TextPos { page, ch })
    }

    /// Con trỏ có nằm trên chữ của đoạn không.
    fn holds(&self, selection: Selection, at: Point<Pixels>) -> bool {
        let Some((page, at, _)) = self.place(at) else {
            return false;
        };
        let text = self.chars(page);
        text.is_some_and(|text| {
            let range = selection.on_page(page, text.chars.len() as u32);
            range.is_some_and(|range| contains(text, range, at))
        })
    }

    /// Khe chữ dưới con trỏ, chỉ khi con trỏ thật sự nằm trên một dòng chữ.
    pub(super) fn on_text(&self, at: Point<Pixels>) -> Option<TextPos> {
        let pos = self.position_at(at)?;
        let line = line_at(self.chars(pos.page)?, pos.ch);
        let end = |ch| TextPos { ch, ..pos };
        let line = Selection {
            anchor: end(line.start),
            head: end(line.end),
        };
        self.holds(line, at).then_some(pos)
    }

    fn highlight_at(&self, at: Point<Pixels>, cx: &App) -> Option<SharedString> {
        let (page, at, _) = self.place(at)?;
        let text = self.chars(page)?;
        // Đoạn tô sau nằm trên.
        self.highlights
            .read(cx)
            .list()
            .iter()
            .rev()
            .find(|h| {
                Selection::from(*h)
                    .on_page(page, text.chars.len() as u32)
                    .is_some_and(|range| contains(text, range, at))
            })
            .map(|h| h.id.clone())
    }

    pub(super) fn close_bars(&mut self) {
        self.bar = false;
        self.editing = None;
    }

    pub(super) fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.stay(cx);
        self.close_bars();
        self.glide = 0.0;
        self.pointer = event.position;
        // Nhấn đúp hay nhấn ba chọn xong ngay: rê thêm vài pixel không được làm mất.
        self.selecting = event.click_count == 1 && !self.has_hand();
        // Lần trước có thể đã nhả chuột ngoài cửa sổ
        self.grabbed = false;
        if self.has_hand() {
            self.hold(event.position);
            return cx.notify();
        }
        if event.click_count == 1 && !event.modifiers.shift && self.grab(event.position, cx) {
            return cx.notify();
        }
        let span = |page: PageIx, r: Range<u32>| Selection {
            anchor: TextPos { page, ch: r.start },
            head: TextPos { page, ch: r.end },
        };
        self.selection = self.position_at(event.position).map(|at| {
            let text = self.chars(at.page);
            match (self.selection, text, event.click_count) {
                (Some(old), _, 1) if event.modifiers.shift => Selection { head: at, ..old },
                (_, Some(text), 2) => span(at.page, word_at(text, at.ch)),
                (_, Some(text), 3..) => span(at.page, line_at(text, at.ch)),
                _ => Selection::at(at),
            }
        });
        if !self.selecting {
            self.bar = self.selection.is_some_and(|s| !s.is_empty());
        }
        cx.notify();
    }

    /// Bấm vào đoạn đang chọn: có thể là bắt đầu kéo nó sang ghi chú, nên chưa bỏ chọn.
    fn grab(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(selection) = self.selection.filter(|s| self.holds(*s, at)) else {
            return false;
        };
        self.selecting = false;
        self.grabbed = true;
        let Some(source) = self.passage() else {
            return false;
        };
        let label = self.first_words(selection, metrics::GHOST_QUOTE).into();
        (self.models.drag).update(cx, |drag, _| drag.press(source, label, at));
        true
    }

    fn passage(&self) -> Option<Source> {
        let (doc, span) = (self.doc, self.selection?.ordered());
        Some(Source::Passage { doc, span })
    }

    /// Bắt đầu kéo thì cất thanh; hủy thì đoạn còn chọn và thanh hiện lại.
    pub(super) fn follow_drag(&mut self, cx: &mut Context<Self>) {
        let drag = self.models.drag.read(cx);
        let quoting = drag.quoting();
        if self.grabbed && quoting {
            self.grabbed = false;
            // Lần bấm ở đây có thể đã nhả ngoài cửa sổ, và thứ đang kéo là đoạn của một tab khác
            self.carried = drag.active.as_ref().map(|a| &a.source) == self.passage().as_ref();
        } else if self.carried && !quoting {
            self.carried = false;
            self.bar = self.selection.is_some();
            cx.notify();
        }
    }

    /// Đã thả vào ghi chú: bỏ chọn như khi bấm Trích. Đoạn quá dài thì không trích được, nên để nguyên.
    pub(super) fn dropped(&mut self, event: &Dropped, cx: &mut Context<Self>) {
        let taken = matches!(event.source, Source::Passage { .. });
        if self.carried && taken && !self.selection.is_some_and(too_long) {
            self.selection = None;
            self.keep_tab(cx);
            cx.notify();
        }
    }

    /// Kéo chọn: nghe cả ngoài pane, vì tay hay trượt ra khỏi mép.
    pub(super) fn drag_to(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.haul(event, cx);
        if !self.selecting {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            // Đã thả chuột ở ngoài cửa sổ.
            return self.release(event.position, cx);
        }
        if self.selection.is_none() && self.pointer != event.position {
            self.explain_missing_text(event.position, cx);
        }
        self.pointer = event.position;
        self.extend_selection();
        cx.notify();
    }

    fn extend_selection(&mut self) {
        let head = self.position_at(self.pointer);
        match (&mut self.selection, head) {
            (Some(selection), Some(head)) => selection.head = head,
            // Bắt đầu ở trang chưa có chữ rồi kéo sang trang đã có.
            (None, Some(head)) => self.selection = Some(Selection::at(head)),
            _ => {}
        }
    }

    pub(super) fn release(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(clicked) = self.let_go() {
            if clicked {
                self.selection = None;
                self.editing = self.highlight_at(at, cx);
                if self.editing.is_none() {
                    self.listen_click(at, cx);
                }
            }
            return cx.notify();
        }
        if std::mem::take(&mut self.grabbed) {
            // Chỉ bấm chứ không kéo
            self.selecting = true;
            self.selection = None;
        }
        if !self.selecting {
            return;
        }
        self.selecting = false;
        self.dragged_at = None;
        self.bar = self.selection.is_some_and(|s| !s.is_empty());
        if !self.bar {
            self.selection = None;
            self.editing = self.highlight_at(at, cx);
            if self.editing.is_none() {
                self.listen_click(at, cx);
            }
        }
        cx.notify();
    }

    fn explain_missing_text(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let page = self.place(at).map(|(page, ..)| page);
        let text = page.and_then(|p| self.texts.get(&p));
        if matches!(text, Some(PageChars::Waiting)) {
            self.show_not_ready(cx);
        }
    }

    fn show_not_ready(&mut self, cx: &mut Context<Self>) {
        if self.notice.is_some() {
            return;
        }
        cx.notify();
        self.notice = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NOTICE).await;
            this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Con trỏ vượt mép trên hoặc dưới khi đang chọn thì trang cuộn theo.
    pub(super) fn follow_pointer(&mut self, window: &Window, cx: &Context<Self>) {
        let y = self.pointer.y;
        let over = if !self.selecting {
            px(0.0)
        } else if y < self.view.top() {
            y - self.view.top()
        } else {
            (y - self.view.bottom()).max(px(0.0))
        };
        if over == px(0.0) {
            self.dragged_at = None;
            return;
        }
        let now = cx.background_executor().now();
        let dt = self
            .dragged_at
            .replace(now)
            .map_or(0.0, |t| (now - t).as_secs_f64());
        self.move_by(f64::from(f32::from(over)) * EDGE_SPEED * dt);
        self.extend_selection();
        Self::again(window, cx);
    }

    pub fn highlight_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.filter(|s| !s.is_empty()) else {
            return;
        };
        if self.saving == Some(selection) {
            return;
        }
        let (start, end) = selection.ordered();
        if end.page.0 - start.page.0 >= ANCHOR_MAX_PAGES {
            return self.error(s::highlight_too_long(ANCHOR_MAX_PAGES), window, cx);
        }
        let view = cx.weak_entity();
        self.saving = Some(selection);
        let done = move |saved, cx: &mut App| {
            view.update(cx, |this, cx| {
                this.saving = None;
                // Đã chọn đoạn khác trong lúc chờ thì để yên.
                if saved && this.selection == Some(selection) {
                    this.selection = None;
                    this.bar = false;
                    cx.notify();
                }
            })
            .ok();
        };
        let color = self.color.get();
        self.highlights.update(cx, |marks, cx| {
            marks.add((start, end), color, done, window, cx);
        });
        self.keep_tab(cx);
    }

    /// Gửi đoạn chọn sang ghi chú. Bỏ chọn ngay, để giữ phím không trích nhiều lần.
    pub(super) fn quote_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.filter(|s| !s.is_empty()) else {
            return;
        };
        if too_long(selection) {
            return self.error(s::quote_too_long(ANCHOR_MAX_PAGES), window, cx);
        }
        self.selection = None;
        self.bar = false;
        self.keep_tab(cx);
        cx.notify();
        self.to_note(selection.ordered(), String::new(), window, cx);
    }

    pub(super) fn to_note(
        &self,
        span: (TextPos, TextPos),
        said: String,
        window: &mut Window,
        cx: &mut App,
    ) {
        let doc = self.doc;
        self.models
            .dispatch(QuotePassage { doc, span, said }, window, cx);
    }

    pub(super) fn error(&self, message: String, window: &mut Window, cx: &mut App) {
        self.models.dispatch(ShowError(message), window, cx);
    }

    pub(super) fn recolor(&mut self, color: u8, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing.take() else {
            return;
        };
        self.color.set(color);
        self.highlights
            .update(cx, |marks, cx| marks.recolor(id, color, window, cx));
        cx.notify();
    }

    pub(super) fn remove_highlight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing.take() else {
            return;
        };
        self.highlights
            .update(cx, |marks, cx| marks.remove(id, window, cx));
        cx.notify();
    }

    /// `Ctrl+Z`: trả lại highlight vừa xóa. Không có thì để khung lo.
    pub(super) fn undo(&mut self, _: &UndoLast, window: &mut Window, cx: &mut Context<Self>) {
        let undone = self
            .highlights
            .update(cx, |marks, cx| marks.undo(window, cx));
        if !undone {
            cx.propagate();
        }
    }

    /// Chép đoạn chọn. Trang nào chưa nạp chữ thì chờ nạp; không bao giờ lặng lẽ chép thiếu.
    pub(super) fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.filter(|s| !s.is_empty()) else {
            return;
        };
        let (start, end) = selection.ordered();
        let pages = || (start.page.0..=end.page.0).map(PageIx);
        let missing: Vec<_> = pages()
            .filter(|page| self.chars(*page).is_none())
            .map(|page| (page, self.source.text(self.doc, page, cx)))
            .collect();
        if missing.is_empty() {
            self.copying = None;
            return copy_text(selection, |page| self.chars(page), cx);
        }
        // Giữ bản riêng: cuộn đi trong lúc chờ thì chữ ở đây có thể bị bỏ.
        let mut loaded: HashMap<_, _> = pages()
            .filter_map(|page| Some((page, self.chars(page)?.clone())))
            .collect();
        self.copying = Some(cx.spawn_in(window, async move |this, cx| {
            let mut failed = None;
            for (page, text) in missing {
                match text.await {
                    Ok(Some(text)) => {
                        loaded.insert(page, text);
                    }
                    Ok(None) => {}
                    Err(error) => failed = Some(error),
                }
            }
            this.update_in(cx, |this, window, cx| {
                if let Some(error) = failed {
                    this.error(error.to_string(), window, cx);
                } else if (start.page.0..=end.page.0).all(|p| loaded.contains_key(&PageIx(p))) {
                    copy_text(selection, |page| loaded.get(&page), cx);
                } else {
                    this.show_not_ready(cx);
                }
            })
            .ok();
        }));
    }

    /// `Esc` thu thẻ, rồi đóng thanh và bỏ chọn; không có gì để đóng thì để khung lo.
    pub(super) fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if self.carried {
            // Khung hủy lượt kéo, đoạn vẫn đang chọn
            return cx.propagate();
        }
        if std::mem::take(&mut self.grabbed) && self.models.drag.read(cx).is_pressed() {
            // Mới nhấn xuống đoạn, chưa kéo: chỉ thôi lần nhấn đó
            (self.models.drag).update(cx, |drag, cx| drag.cancel(cx));
            self.bar = self.selection.is_some();
            return cx.notify();
        }
        if self.fold_card(window, cx) {
            return;
        }
        let edited = self.editing.take().is_some();
        let selected = self.selection.take().is_some();
        if !edited && !selected {
            return cx.propagate();
        }
        self.close_bars();
        cx.notify();
    }

    /// Dòng đầu và dòng cuối của một đoạn, tính từ góc pane.
    pub(super) fn ends(&self, selection: Selection) -> Option<[Bounds<Pixels>; 2]> {
        let (start, end) = selection.ordered();
        let origin = self.view.origin;
        let mut lines = Vec::new();
        for page in [start.page, end.page] {
            let whole = self.page_bounds(page)?;
            let Some(text) = self.chars(page) else {
                continue;
            };
            if let Some(range) = selection.on_page(page, text.chars.len() as u32) {
                lines.extend(line_rects(text, range).into_iter().map(|r| {
                    let mut b = on_page(r, whole);
                    b.origin -= origin;
                    b
                }));
            }
        }
        Some([*lines.first()?, *lines.last()?])
    }
}

fn copy_text<'a>(selection: Selection, chars: impl Fn(PageIx) -> Option<&'a PageText>, cx: &App) {
    let text = selected_text(selection, chars);
    if !text.is_empty() {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

pub(super) fn on_page(r: [f32; 4], whole: Bounds<Pixels>) -> Bounds<Pixels> {
    let x = |v: f32| whole.origin.x + whole.size.width * v;
    let y = |v: f32| whole.origin.y + whole.size.height * v;
    Bounds::from_corners(point(x(r[0]), y(r[1])), point(x(r[2]), y(r[3])))
}

/// Thứ tự màu của [`Highlight::color`].
pub(super) fn highlight_color(color: u8, paper: PaperTheme, t: &Theme) -> Hsla {
    use tokens::paper as p;
    match (paper, color) {
        (PaperTheme::Dark, 1) => p::dark_hl_green(),
        (PaperTheme::Dark, 2) => p::dark_hl_blue(),
        (PaperTheme::Dark, 3) => p::dark_hl_pink(),
        (PaperTheme::Dark, _) => p::dark_hl_yellow(),
        (_, 1) => t.hl_green,
        (_, 2) => t.hl_blue,
        (_, 3) => t.hl_pink,
        _ => t.hl_yellow,
    }
}
