use super::find::{FindBar, FindClosed};
use super::pdf::PdfView;
use super::placeholder::{ContentProvider, QuoteAt, TabContent};
use crate::actions::{GoBack, LocatePdf, RemoveItem, UseNewFile, key_label, keys};
use crate::model::drag::{PaneArea as PaneGeometry, SharedGeometry};
use crate::model::layout::PaneBox;
use crate::model::{Layout, Models};
use crate::service::{DocStatus, ItemId, PdfItem};
use crate::strings as s;
use crate::theme::tokens::{size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::{MenuEntry, float};
use crate::ui::{Button, KeepFocus, Wood, icon, wood};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, CursorStyle, Entity, EventEmitter,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, ScrollHandle, StatefulInteractiveElement,
    StyleRefinement, Styled, Task, Window, accesskit::Role, canvas, div, prelude::FluentBuilder,
    px, relative,
};
use gpui_kit::TestSupportExt;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use zbook_core::NoteId;
use zbook_core::workspace::{Pane, Side, Tab, TabId, TabKind};

pub enum PanesEvent {
    Menu {
        /// Người nhận lấy ra dùng: action không chép được.
        entries: RefCell<Vec<MenuEntry>>,
        at: Point<Pixels>,
    },
    /// Vừa đổi hoặc đóng tab: đưa bàn phím vào nội dung đang mở.
    Focus,
}

/// Tối đa hai pane, vạch chia, dải tab và thanh dưới.
pub struct PaneArea {
    pub(super) models: Models,
    provider: Rc<dyn ContentProvider>,
    /// Khóa có cả loại tab: mỗi project đánh số tab lại từ đầu, nên hai project có thể trùng `TabId`.
    contents: HashMap<(TabId, TabKind), TabContent>,
    /// Thanh tìm trong file, mỗi tab một thanh.
    finds: HashMap<TabId, Entity<FindBar>>,
    pub(super) scroll: [ScrollHandle; 2],
    /// Tab đang mở ở lần vẽ trước, để cuộn dải tab khi đổi.
    shown: [Option<TabId>; 2],
    dividing: bool,
    over_divider: bool,
}

impl EventEmitter<PanesEvent> for PaneArea {}

impl PaneArea {
    pub fn new(models: Models, provider: Rc<dyn ContentProvider>, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.layout, |this, layout, cx| {
            this.forget_closed(layout, cx);
            cx.notify();
        })
        .detach();
        cx.observe(&models.drag, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.reading, |_, _, cx| cx.notify()).detach();
        // Trình nghe mở hay đóng thì chip "Quay lại" dời chỗ
        let mut heard = None;
        cx.observe(&models.listen, move |_, listen, cx| {
            let now = listen.read(cx).current().map(|(doc, _)| doc);
            if std::mem::replace(&mut heard, now) != now {
                cx.notify();
            }
        })
        .detach();
        Self {
            models,
            provider,
            contents: HashMap::new(),
            finds: HashMap::new(),
            scroll: Default::default(),
            shown: [None; 2],
            dividing: false,
            over_divider: false,
        }
    }

    fn forget_closed(&mut self, layout: Entity<Layout>, cx: &App) {
        let layout = layout.read(cx);
        let live: HashSet<_> = layout
            .panes()
            .iter()
            .chain(layout.motion.iter().filter_map(|m| m.closing.as_ref()))
            .flat_map(|p| p.tabs.iter().map(|t| (t.id, t.kind)))
            .collect();
        self.contents.retain(|id, _| live.contains(id));
        self.finds
            .retain(|id, _| live.iter().any(|(tab, _)| tab == id));
    }

    /// Sang project khác: `TabId` đánh số lại từ đầu nên nội dung cũ không dùng lại được.
    pub fn leave_project(&mut self, cx: &mut Context<Self>) {
        self.contents.clear();
        self.finds.clear();
        self.shown = [None; 2];
        cx.notify();
    }

    /// Trước khi thoát, xem [`ContentProvider::settle`].
    pub fn settle(&self, cx: &mut App) -> Task<Vec<NoteId>> {
        self.provider.settle(cx)
    }

    /// Xem [`ContentProvider::quote`].
    pub fn quote(
        &self,
        note: NoteId,
        block: &str,
        at: QuoteAt,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.provider.quote(note, block, at, window, cx)
    }

    /// Đưa bàn phím vào nội dung đang mở.
    pub fn focus_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.models.layout.read(cx).workspace.active_tab() {
            self.ensure(tab, window, cx);
            let focus = self.contents[&(tab.id, tab.kind)].focus.clone();
            window.focus(&focus, cx);
        }
    }

    fn ensure(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if !self.contents.contains_key(&(tab.id, tab.kind)) {
            let content = self.provider.clone().open(tab, &self.models, window, cx);
            self.contents.insert((tab.id, tab.kind), content);
        }
    }

    /// PDF đang hiện để hỏi về nó: pane đang focus trước, rồi tới pane kia.
    pub fn pdf_shown(&self, cx: &App) -> Option<(usize, Entity<PdfView>)> {
        let layout = self.models.layout.read(cx);
        let focused = layout.workspace.focused();
        [focused, 1 - focused].into_iter().find_map(|pane| {
            let tab = layout.active_in(pane)?;
            let body = &self.contents.get(&(tab.id, tab.kind))?.body;
            Some((pane, body.clone().downcast::<PdfView>().ok()?))
        })
    }

    /// Mở thanh tìm cho file đang đọc ở pane đang focus.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let layout = self.models.layout.read(cx);
        let (Some(tab), Some(item)) = (layout.workspace.active_tab(), layout.active_item()) else {
            return;
        };
        let models = self.models.clone();
        let bar = self.finds.entry(tab.id).or_insert_with(|| {
            let bar = cx.new(|cx| FindBar::new(tab, item, models, window, cx));
            let id = tab.id;
            cx.subscribe(&bar, move |this, _, _: &FindClosed, cx| {
                this.finds.remove(&id);
                cx.emit(PanesEvent::Focus);
                cx.notify();
            })
            .detach();
            bar
        });
        bar.clone().update(cx, |bar, cx| bar.enter(window, cx));
        cx.notify();
    }

    pub fn find_bar(&self, tab: TabId) -> Option<&Entity<FindBar>> {
        self.finds.get(&tab)
    }

    /// Chip "Quay lại" sau một cú nhảy.
    fn back_chip(&self, pane: usize, tab: Tab, cx: &Context<Self>) -> Option<AnyElement> {
        let t = theme(cx);
        let spot = self.models.reading.read(cx).chip(pane, tab.id, cx)?;
        let title = self.models.library.read(cx).tab_title(spot.kind);
        let label = s::back_to(&title, spot.page.map(|p| p.display()));
        let ring = t.focus_ring();
        // Trình nghe chiếm chỗ ngay trên thanh dưới
        let player = matches!(tab.kind, TabKind::Pdf(doc)
            if self.models.listen.read(cx).view(doc).is_some());
        let lift = if player { metrics::PLAYER_H } else { 0.0 };
        Some(
            float(cx)
                .id(("back", pane))
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .tab_index(0)
                .keep_focus()
                .absolute()
                .right(px(space::S24))
                .bottom(px(metrics::CHIP_BOTTOM + lift))
                .max_w(relative(metrics::CHIP_MAX))
                .occlude()
                .h_row()
                .gap(px(space::S6))
                .h(px(size::BUTTON))
                .px(px(space::S12))
                .rounded(px(metrics::CHIP_RADIUS))
                .medium()
                .focus_visible(move |d| d.shadow(ring))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.models.dispatch(GoBack, window, cx);
                }))
                .child(icon(IconName::ArrowLeft, metrics::ICON_SM, t.text_primary))
                .child(div().min_w_0().truncate().child(label))
                .child(
                    div()
                        .flex_none()
                        .text(text::SMALL)
                        .text_color(t.text_tertiary)
                        .child(key_label(keys::BACK)),
                )
                .into_any_element(),
        )
    }

    fn area(&self, cx: &App) -> f32 {
        self.models.layout.read(cx).area
    }

    fn pane(
        &mut self,
        pane: &Pane,
        at: PaneBox,
        index: Option<usize>,
        moving: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = index == Some(self.models.layout.read(cx).workspace.focused());
        let active = pane.tabs.get(pane.active).copied();
        if let Some(tab) = active {
            self.ensure(tab, window, cx);
        }
        // Pane mới giữ nguyên bề rộng đích, chỉ phần nhìn thấy rộng ra: chữ không xuống dòng lại giữa chừng
        let inner = if moving { at.content } else { at.width };
        let message = active.and_then(|tab| match tab.kind {
            TabKind::Pdf(id) => {
                let pdf = self.models.library.read(cx).pdf(id)?.clone();
                self.message(&pdf, cx)
            }
            _ => None,
        });
        let blocked = message.is_some();
        let content = active.and_then(|tab| self.contents.get(&(tab.id, tab.kind)));
        let full = StyleRefinement::default().size_full();
        let body: Option<AnyElement> =
            message.or_else(|| content.map(|c| c.body.clone().cached(full).into_any_element()));
        let status = content
            .filter(|_| !blocked)
            .map(|c| c.status.clone().into_any_element());
        let strip = self.strip(pane, index, focused, inner, cx);
        let tab = active.filter(|_| !blocked).map(|t| t.id);
        let find = tab.and_then(|tab| self.finds.get(&tab)).map(|bar| {
            div()
                .absolute()
                .top(px(metrics::FIND_TOP))
                .left(px(metrics::FIND_TOP))
                .right(px(metrics::FIND_RIGHT))
                .flex()
                .justify_end()
                .child(div().w_full().max_w(px(metrics::FIND_W)).child(bar.clone()))
        });
        let shown = active.filter(|_| !blocked);
        let chip = (index.zip(shown)).and_then(|(pane, tab)| self.back_chip(pane, tab, cx));
        let t = theme(cx);
        div()
            .id(("pane", index.unwrap_or(2)))
            .test_support()
            .role(Role::TabPanel)
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(at.x))
            .w(px(at.width))
            .overflow_hidden()
            .bg(t.bg_surface)
            .when_some(index, |d, index| {
                d.capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                    this.models
                        .layout
                        .update(cx, |layout, cx| layout.focus(index, cx));
                }))
            })
            .child(
                div()
                    .v_stack()
                    .w(px(inner))
                    .h_full()
                    .child(strip)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .justify_center()
                            .overflow_hidden()
                            .relative()
                            .children(wood(Wood::Leaf, cx))
                            .child(div().flex_none().w(px(at.content)).h_full().children(body))
                            .children(find)
                            .children(chip),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w_full()
                            .relative()
                            .h(px(size::STATUSBAR))
                            .bg(t.bg_chrome)
                            .children(wood(Wood::Strip, cx))
                            .border_t_1()
                            .border_color(t.border_subtle)
                            .children(status),
                    ),
            )
            .into_any_element()
    }

    /// Màn báo giữa pane khi không mở được file; một khuôn cho mọi trường hợp.
    fn message(&self, pdf: &PdfItem, cx: &Context<Self>) -> Option<AnyElement> {
        let t = theme(cx);
        let id = pdf.id;
        let (name, color, title, body) = match &pdf.status {
            DocStatus::Missing => (
                IconName::FileQuestion,
                t.warning,
                s::FILE_MISSING.to_owned(),
                s::last_seen(&pdf.path.display().to_string()),
            ),
            DocStatus::DriveOff(drive) => (
                IconName::HardDrive,
                t.text_secondary,
                s::drive_off(drive),
                s::drive_off_body(
                    self.models.library.read(cx).same_status(&pdf.status),
                    pdf.last_page.map(|p| p.display()),
                ),
            ),
            DocStatus::Changed => (
                IconName::TriangleAlert,
                t.warning,
                s::FILE_CHANGED.to_owned(),
                s::file_changed_body(&pdf.path.display().to_string()),
            ),
            _ => return None,
        };
        let missing = pdf.status == DocStatus::Missing;
        let changed = pdf.status == DocStatus::Changed;
        let find = match pdf.status {
            DocStatus::Missing => s::FIND_AGAIN,
            DocStatus::Changed => s::FIND_OLD_FILE,
            _ => s::FIND_ELSEWHERE,
        };
        let locate = Button::new("locate", find)
            .icon(IconName::FolderOpen)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.models.dispatch(LocatePdf(id), window, cx)
            }));
        Some(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .relative()
                .bg(t.bg_sunken)
                .children(wood(Wood::Desk, cx))
                .child(
                    div()
                        .v_stack()
                        .items_center()
                        .gap(px(space::S12))
                        .w_full()
                        .max_w(px(metrics::MESSAGE_W))
                        .px(px(space::S24))
                        .text_center()
                        .child(icon(name, metrics::ICON_LG, color))
                        .child(
                            div()
                                .v_stack()
                                .gap(px(space::S4))
                                .child(div().text(text::DIALOG_TITLE).child(title))
                                .child(div().text_color(t.text_secondary).child(body)),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_center()
                                .gap(px(space::S8))
                                .mt(px(space::S4))
                                .when(missing, |d| {
                                    d.child(Button::new("remove", s::REMOVE_PDF).on_click(
                                        cx.listener(move |this, _, window, cx| {
                                            this.models.dispatch(
                                                RemoveItem(ItemId::Pdf(id)),
                                                window,
                                                cx,
                                            )
                                        }),
                                    ))
                                })
                                .child(if missing { locate.primary() } else { locate })
                                .when(changed, |d| {
                                    let replace = Button::new("use-new", s::USE_NEW_FILE);
                                    d.child(replace.primary().on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            this.models.dispatch(UseNewFile(id), window, cx)
                                        },
                                    )))
                                }),
                        ),
                )
                .into_any_element(),
        )
    }

    fn divider(&self, x: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let lit = self.dividing || self.over_divider;
        let hit = size::DIVIDER_HIT;
        div()
            .id("divider")
            .test_support()
            .role(Role::Splitter)
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(x - (hit - size::DIVIDER) / 2.0))
            .w(px(hit))
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if this.over_divider != *over {
                    this.over_divider = *over;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if event.click_count == 2 {
                        this.dividing = false;
                        this.models
                            .layout
                            .update(cx, |layout, cx| layout.reset_split(cx));
                    } else {
                        this.dividing = true;
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .when(lit, |d| {
                        d.left(px((hit - metrics::TAB_LINE) / 2.0))
                            .w(px(metrics::TAB_LINE))
                            .bg(t.accent)
                    })
                    .when(!lit, |d| {
                        d.left(px((hit - size::DIVIDER) / 2.0))
                            .w(px(size::DIVIDER))
                            .bg(t.border_subtle)
                    }),
            )
    }

    /// Theo chuột trên cả cửa sổ trong lúc kéo vạch chia.
    fn divide(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let area = self.area(cx);
        div()
            .absolute()
            .inset_0()
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .child(
                canvas(
                    |bounds, _, _| bounds,
                    move |_, bounds: Bounds<Pixels>, window, _| {
                        let moved = view.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                            if !phase.capture() {
                                return;
                            }
                            moved.update(cx, |this, cx| {
                                if event.pressed_button != Some(MouseButton::Left) {
                                    this.dividing = false;
                                    cx.notify();
                                    return;
                                }
                                let x = f32::from(event.position.x - bounds.left());
                                this.models
                                    .layout
                                    .update(cx, |layout, cx| layout.set_split(x / area, area, cx));
                            });
                        });
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                            if phase.capture() {
                                view.update(cx, |this, cx| {
                                    this.dividing = false;
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .size_full(),
            )
    }

    /// Nhả vạch chia khi bấm Esc.
    pub fn stop_dividing(&mut self, cx: &mut Context<Self>) -> bool {
        let was = std::mem::take(&mut self.dividing);
        if was {
            cx.notify();
        }
        was
    }
}

/// Ghi vị trí pane và từng tab cho lớp kéo thả. Đặt ở cuối dải tab.
pub(super) fn record(
    geometry: SharedGeometry,
    index: usize,
    scroll: ScrollHandle,
    count: usize,
) -> impl IntoElement {
    canvas(
        move |bounds, _, _| {
            if let Some(pane) = geometry.borrow_mut().panes.get_mut(index) {
                pane.bounds.origin = bounds.origin;
                pane.bounds.size.width = bounds.size.width;
                let shift = scroll.offset();
                pane.tabs = (0..count)
                    .filter_map(|i| scroll.bounds_for_item(i))
                    .map(|b| b + shift)
                    .collect();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

impl Render for PaneArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        let (panes, motion, boxes, area) = {
            let layout = self.models.layout.read(cx);
            let motion = layout.motion.clone();
            let shown = motion.as_ref().map(|m| (m.side, m.shown.value(now)));
            (
                layout.panes().to_vec(),
                motion,
                layout.boxes(layout.area, shown),
                layout.area,
            )
        };
        if motion.is_some() {
            window.request_animation_frame();
        }
        for (i, pane) in panes.iter().enumerate() {
            let active = pane.tabs.get(pane.active).map(|t| t.id);
            if self.shown[i] != active {
                self.shown[i] = active;
                self.scroll[i].scroll_to_item(pane.active);
            }
        }
        let height = window.viewport_size().height - px(size::TITLEBAR);
        self.models.geometry.borrow_mut().panes = panes
            .iter()
            .map(|_| PaneGeometry {
                bounds: Bounds::new(Point::default(), gpui::size(px(area), height)),
                tabs: Vec::new(),
            })
            .collect();

        // Pane đang khép nằm trong ảnh chụp, không còn trong workspace
        let closing = motion
            .as_ref()
            .and_then(|m| Some((m.side, m.closing.clone()?)));
        let mut slots: Vec<(Pane, Option<usize>, bool)> = panes
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let opening = closing.is_none()
                    && motion
                        .as_ref()
                        .is_some_and(|m| (m.side == Side::Left) == (i == 0));
                (p, Some(i), opening)
            })
            .collect();
        if let Some((side, pane)) = closing {
            let at = if side == Side::Left { 0 } else { slots.len() };
            slots.insert(at, (pane, None, true));
        }
        let divider = (boxes.len() == 2).then(|| boxes[1].x - size::DIVIDER);
        let rows: Vec<AnyElement> = slots
            .iter()
            .zip(&boxes)
            .map(|((pane, index, moving), at)| self.pane(pane, *at, *index, *moving, window, cx))
            .collect();
        div()
            .id("panes")
            .relative()
            .size_full()
            .overflow_hidden()
            .text(text::UI)
            .children(rows)
            .children(divider.map(|x| self.divider(x, cx)))
            .when(self.dividing, |d| d.child(self.divide(cx)))
    }
}
