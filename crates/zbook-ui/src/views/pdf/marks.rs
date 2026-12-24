//! Chọn chữ và highlight trong [`PdfView`] (PDF-04, PDF-07, PDF-08).

use super::source::PageText;
use super::{
    Highlight, PageChars, PdfView, Selection, contains, hit, line_at, line_rects, selected_text,
    word_at,
};
use crate::actions::{Cancel, ShowError, UndoLast};
use crate::service::PaperTheme;
use crate::theme::{Theme, metrics, tokens};
use gpui::{
    Bounds, ClipboardItem, Context, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, SharedString, Task, Window, point, px,
};
use std::ops::Range;
use std::time::Duration;
use zbook_core::PageIx;
use zbook_core::anchor::TextPos;

/// Câu "đang nhận dạng chữ" hiện bao lâu.
const NOTICE: Duration = Duration::from_millis(1800);
/// Kéo chọn ra ngoài mép: mỗi giây cuộn bấy nhiêu lần quãng con trỏ vượt mép.
const EDGE_SPEED: f64 = 8.0;

impl PdfView {
    fn chars(&self, page: PageIx) -> Option<&PageText> {
        self.texts.get(&page)?.ready()
    }

    /// Nền của highlight và vùng chọn trên một trang.
    pub(super) fn marks(
        &self,
        page: PageIx,
        whole: Bounds<Pixels>,
        paper: PaperTheme,
        colors: &Theme,
    ) -> Vec<(Bounds<Pixels>, Hsla)> {
        let Some(text) = self.chars(page) else {
            return Vec::new();
        };
        let len = text.chars.len() as u32;
        let paint = |selection: Selection, color: Hsla| {
            selection
                .on_page(page, len)
                .map(|range| line_rects(text, range))
                .unwrap_or_default()
                .into_iter()
                .map(move |r| {
                    let mut b = on_page(r, whole);
                    b.origin.y -= px(metrics::MARK_PAD);
                    b.size.height += px(metrics::MARK_PAD * 2.0);
                    (b, color)
                })
        };
        let selected = colors.accent.opacity(if colors.dark { 0.32 } else { 0.25 });
        self.highlights
            .iter()
            .flat_map(|h| paint(h.into(), highlight_color(h.color, paper, colors)))
            .chain(self.selection.into_iter().flat_map(|s| paint(s, selected)))
            .collect()
    }

    /// Trang dưới con trỏ, và vị trí trong trang theo tỉ lệ. Ngoài trang thì kẹp về mép.
    fn place(&mut self, at: Point<Pixels>) -> Option<(PageIx, [f32; 2], Bounds<Pixels>)> {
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
    fn position_at(&mut self, at: Point<Pixels>) -> Option<TextPos> {
        let (page, at, whole) = self.place(at)?;
        let aspect = f32::from(whole.size.width) / f32::from(whole.size.height).max(1.0);
        let ch = hit(self.chars(page)?, at, aspect)?;
        Some(TextPos { page, ch })
    }

    fn highlight_at(&mut self, at: Point<Pixels>) -> Option<SharedString> {
        let (page, at, _) = self.place(at)?;
        let text = self.chars(page)?;
        // Đoạn tô sau nằm trên.
        self.highlights
            .iter()
            .rev()
            .find(|h| {
                Selection::from(*h)
                    .on_page(page, text.chars.len() as u32)
                    .is_some_and(|range| contains(text, range, at))
            })
            .map(|h| h.id.clone())
    }

    pub fn selected_text(&self) -> Option<String> {
        let text = selected_text(self.selection?, |page| self.chars(page));
        (!text.is_empty()).then_some(text)
    }

    pub fn highlights(&self) -> &[Highlight] {
        &self.highlights
    }

    pub(super) fn close_bars(&mut self) {
        self.bar = false;
        self.editing = None;
    }

    pub(super) fn press(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.close_bars();
        self.glide = 0.0;
        self.pointer = event.position;
        // Nhấn đúp hay nhấn ba chọn xong ngay: rê thêm vài pixel không được làm mất.
        self.selecting = event.click_count == 1;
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

    /// Kéo chọn: nghe cả ngoài pane, vì tay hay trượt ra khỏi mép.
    pub(super) fn drag_to(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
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
        if !self.selecting {
            return;
        }
        self.selecting = false;
        self.dragged_at = None;
        self.bar = self.selection.is_some_and(|s| !s.is_empty());
        if !self.bar {
            self.selection = None;
            self.editing = self.highlight_at(at);
        }
        cx.notify();
    }

    fn explain_missing_text(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let page = self.place(at).map(|(page, ..)| page);
        let text = page.and_then(|p| self.texts.get(&p));
        if !matches!(text, Some(PageChars::Waiting)) || self.notice.is_some() {
            return;
        }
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

    pub(super) fn put_highlight(&mut self, mark: Highlight) {
        match self.highlights.iter_mut().find(|h| h.id == mark.id) {
            Some(old) => *old = mark,
            None => self.highlights.push(mark),
        }
    }

    /// Chạy một lệnh ghi; hỏng thì báo và để nguyên màn hình như trước.
    fn write<T: 'static>(
        &mut self,
        task: Task<anyhow::Result<T>>,
        done: impl FnOnce(&mut Self, T) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(value) => done(this, value),
                    Err(error) => {
                        let models = this.models.clone();
                        models.dispatch(ShowError(error.to_string()), window, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        // Đóng tab ngay sau khi tô thì lệnh ghi vẫn phải chạy hết.
        .detach();
    }

    pub fn highlight_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.filter(|s| !s.is_empty()) else {
            return;
        };
        let (start, end) = selection.ordered();
        let color = self.color.get();
        let task = self.source.add_highlight(self.doc, start, end, color, cx);
        let done = move |this: &mut Self, mark| {
            this.put_highlight(mark);
            // Đã chọn đoạn khác trong lúc chờ thì để yên.
            if this.selection == Some(selection) {
                this.selection = None;
                this.bar = false;
            }
        };
        self.write(task, done, window, cx);
        self.keep_tab(cx);
    }

    pub(super) fn recolor(&mut self, color: u8, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing.take() else {
            return;
        };
        self.color.set(color);
        let task = self.source.recolor_highlight(&id, color, cx);
        let done = move |this: &mut Self, ()| {
            if let Some(mark) = this.highlights.iter_mut().find(|h| h.id == id) {
                mark.color = color;
            }
        };
        self.write(task, done, window, cx);
    }

    pub(super) fn remove_highlight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing.take() else {
            return;
        };
        let task = self.source.remove_highlight(&id, cx);
        let done = move |this: &mut Self, ()| {
            if let Some(at) = this.highlights.iter().position(|h| h.id == id) {
                this.removed.push(this.highlights.remove(at));
            }
        };
        self.write(task, done, window, cx);
    }

    /// `Ctrl+Z`: trả lại highlight vừa xóa. Không có thì để khung lo.
    pub(super) fn undo(&mut self, _: &UndoLast, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mark) = self.removed.pop() else {
            return cx.propagate();
        };
        let task = self.source.restore_highlight(&mark.id, cx);
        self.write(task, |this, ()| this.put_highlight(mark), window, cx);
    }

    pub(super) fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// `Esc` đóng thanh và bỏ chọn; không có gì để đóng thì để khung lo.
    pub(super) fn cancel(&mut self, _: &Cancel, _: &mut Window, cx: &mut Context<Self>) {
        let edited = self.editing.take().is_some();
        let selected = self.selection.take().is_some();
        if !edited && !selected {
            return cx.propagate();
        }
        self.close_bars();
        cx.notify();
    }

    /// Dòng đầu và dòng cuối của một đoạn, tính từ góc pane.
    pub(super) fn ends(&mut self, selection: Selection) -> Option<[Bounds<Pixels>; 2]> {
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

fn on_page(r: [f32; 4], whole: Bounds<Pixels>) -> Bounds<Pixels> {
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
