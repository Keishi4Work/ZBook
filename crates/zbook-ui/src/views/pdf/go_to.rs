//! Đi tới một chỗ trong file: ô nhập số trang ở thanh dưới, và mục lục (ui/pdf.md mục 2).

use super::outline::{self, OutlineEvent};
use super::{Jump, Load, PdfView, ViewAnchor};
use crate::service::DocStatus;
use crate::strings as s;
use crate::theme::tokens::{motion, space, text};
use crate::theme::{StyledExt, Tween, metrics, still, theme};
use crate::ui::menu::float;
use gpui::{
    App, AppContext, Context, Div, Entity, InteractiveElement, ParentElement,
    StatefulInteractiveElement, Styled, Subscription, Window, accesskit::Role, div, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::{InputEvent, InputState};
use zbook_core::PageIx;

/// Ô nhập số trang đang mở.
pub struct PageInput {
    pub input: Entity<InputState>,
    _heard: Subscription,
}

impl PdfView {
    /// Bề rộng cả pane, gồm mục lục.
    pub fn pane_width(&self, cx: &App) -> f32 {
        self.models.layout.read(cx).content_width(self.tab.id)
    }

    /// Nhảy và nhớ chỗ cũ, để chip "Quay lại" và `Alt+←` về được.
    fn leap(&mut self, to: ViewAnchor, cx: &mut Context<Self>) {
        self.stay(cx);
        // Tự tìm tới chỗ khác trong file là đang đọc nó
        self.keep_tab(cx);
        let (tab, reading) = (self.tab, self.models.reading.clone());
        let pane = self.models.layout.read(cx).workspace.find(tab.id);
        if let Some((pane, _)) = pane.filter(|_| to.page != self.page()) {
            reading.update(cx, |reading, cx| {
                let from = reading.spot(tab);
                reading.leave(pane, from, cx);
                reading.land(pane, tab.id, Some(to.page), cx);
            });
        }
        self.jump_to(Jump::Under(to), cx);
    }

    pub fn page_input(&self) -> Option<&PageInput> {
        self.page_input.as_ref()
    }

    /// Mở ô nhập số trang, chọn sẵn số trang đang xem để gõ đè.
    pub fn ask_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_count() == 0 {
            return;
        }
        self.load_outline(cx);
        let page = self.page().display().to_string();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(page));
        input.update(cx, |input, cx| {
            input.select_all(window, cx);
            input.focus(window, cx);
        });
        let heard = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                if let Some(page) = this.typed_page(cx) {
                    this.close_page_input(window, cx);
                    this.leap(ViewAnchor { page, y_frac: 0.0 }, cx);
                }
            }
            InputEvent::Blur => {
                this.page_input = None;
                cx.notify();
            }
            _ => cx.notify(),
        });
        self.page_input = Some(PageInput {
            input,
            _heard: heard,
        });
        cx.notify();
    }

    /// Trả bàn phím về trang sách.
    pub fn close_page_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page_input.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Trang đang gõ, `None` khi không có trang đó.
    fn typed_page(&self, cx: &App) -> Option<PageIx> {
        let typed = self.page_input.as_ref()?.input.read(cx).value();
        let page = PageIx::from_display(typed.trim().parse().ok()?)?;
        (page.0 < self.page_count()).then_some(page)
    }

    /// Nói trước số trang đang gõ dẫn tới mục nào.
    pub(super) fn page_hint(&self, cx: &App) -> Option<Div> {
        self.page_input.as_ref()?;
        let page = self.typed_page(cx);
        let line = match page {
            Some(page) => self.outline.read(cx).title_on(page),
            None => Some(s::only_pages(self.page_count()).into()),
        };
        let enter = page.map(|_| {
            div()
                .flex_none()
                .text(text::LABEL)
                .text_color(theme(cx).text_tertiary)
                .child(s::ENTER_TO_GO)
        });
        let hint = float(cx)
            .id("page-hint")
            .test_support()
            .role(Role::Status)
            .aria_label(line.clone().unwrap_or(s::ENTER_TO_GO.into()))
            .h_row()
            .max_w_full()
            .gap(px(space::S8 + space::S2))
            .px(px(space::S8 + space::S2))
            .py(px(space::S6))
            .text(text::UI)
            .children(line.map(|line| div().min_w_0().truncate().child(line)))
            .children(enter);
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(space::S8))
                .px(px(space::S12))
                .flex()
                .justify_center()
                .child(hint),
        )
    }

    // Mục lục

    pub fn shows_outline(&self, cx: &App) -> bool {
        let open = matches!(self.load, Load::Ready);
        open && self.outlined && (self.outline_over || !self.outline_floats(cx))
    }

    pub fn toggle_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_outline(cx) {
            return self.close_outline(window, cx);
        }
        if !matches!(self.load, Load::Ready) {
            return;
        }
        self.outlined = true;
        self.outline_over = self.outline_floats(cx);
        self.load_outline(cx);
        let focus = self.outline.read(cx).focus().clone();
        window.focus(&focus, cx);
        cx.notify();
    }

    fn close_outline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.outlined = false;
        if self.outline.read(cx).focus().contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    pub(super) fn hear_outline(
        &mut self,
        event: &OutlineEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            OutlineEvent::Close => self.close_outline(window, cx),
            OutlineEvent::Go(i, at) => {
                self.leap(*at, cx);
                // Cuối file thì mục vừa bấm không lên được mép trên: vẫn tô nó cho tới khi cuộn
                self.picked = true;
                (self.outline).update(cx, |outline, cx| outline.follow(Some(*i), cx));
                if self.outline_floats(cx) {
                    self.outlined = false;
                }
                window.focus(&self.focus, cx);
            }
        }
    }

    fn outline_floats(&self, cx: &App) -> bool {
        self.pane_width(cx) < metrics::OUTLINE_FLOATS
    }

    /// Hỏi lại khi việc nền có thể vừa đọc xong mục lục.
    pub(super) fn load_outline(&mut self, cx: &mut Context<Self>) {
        if self.outline.read(cx).is_loaded() {
            return;
        }
        let task = self.source.outline(self.doc, cx);
        self.outline_task = Some(cx.spawn(async move |this, cx| {
            let found = task.await.unwrap_or_default();
            this.update(cx, |this, cx| {
                // Đọc xong cả file mà không có thì là không có. Đang khóa hay đang thiếu file thì chưa biết được
                let read = this.status == DocStatus::Ready;
                if let Some(items) = found.or_else(|| read.then(Vec::new)) {
                    this.outline
                        .update(cx, |outline, cx| outline.set(items, cx));
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Chỗ mắt đang đọc: dưới mép trên của vùng nhìn một quãng.
    pub(super) fn reading_line(&self) -> ViewAnchor {
        let top = self.pages.offset(self.center) - self.height() / 2.0;
        (self.pages).anchor(top + self.height() * f64::from(metrics::OUTLINE_LINE))
    }

    /// Đang giữa lúc dựng khung hình, nên việc tô mục đang đọc để tới khung sau.
    pub(super) fn follow_outline(&mut self, cx: &mut Context<Self>) {
        if !self.outlined || self.picked {
            return;
        }
        let outline = self.outline.read(cx);
        let now = outline.find(self.reading_line());
        if now != outline.now() {
            let outline = self.outline.clone();
            cx.defer(move |cx| outline.update(cx, |outline, cx| outline.follow(now, cx)));
        }
    }

    /// Mục lục cạnh trang hoặc nổi trên trang, cập nhật phần bề rộng nó lấy của trang.
    pub(super) fn outline_panel(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (Option<Div>, Option<Div>) {
        let floats = self.outline_floats(cx);
        let shown = self.shows_outline(cx);
        self.outline_over &= floats;
        let to = if shown && !floats {
            metrics::OUTLINE_W
        } else {
            0.0
        };
        let now = cx.background_executor().now();
        if self.outline_side.to != to {
            let from = match still(cx) || floats {
                true => to,
                false => self.outline_side.value(now),
            };
            self.outline_side = Tween::new(from, to, motion::LAYOUT, now);
        }
        self.outline_w = self.outline_side.value(now).round();
        if !self.outline_side.done(now) && self.outline_side.from != to {
            Self::again(window, cx);
        }
        // Có mặt ngay từ khung đầu, khi còn rộng 0, để giữ được bàn phím vừa trao cho nó
        let docked = (self.outline_w > 0.0 || to > 0.0).then(|| {
            div()
                .relative()
                .flex_none()
                .h_full()
                .w(px(self.outline_w))
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .child(self.outline.clone()),
                )
        });
        let float = (shown && floats).then(|| outline::floating(self.outline.clone(), cx));
        (docked, float)
    }

    pub fn outline_list(&self) -> &Entity<super::Outline> {
        &self.outline
    }
}
