//! Dải tab 34 px của một pane.

use super::panes::{PaneArea, PanesEvent};
use crate::actions::{ActivateTab, CloseOtherTabs, CloseTab, KeepTab, OpenTabLeft, OpenTabRight, keys};
use crate::model::drag::Source;
use crate::strings as s;
use crate::theme::tokens::{size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::{MenuEntry, MenuItem};
use crate::ui::{IconButton, kind_icon};
use gpui::{
    AnyElement, ClickEvent, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, StatefulInteractiveElement, Styled, Window, accesskit::Role, div,
    prelude::FluentBuilder, px,
};
use zbook_core::workspace::{Pane, Tab};

impl PaneArea {
    /// `index` là `None` với pane đang khép: chỉ vẽ, không bấm được.
    pub(super) fn strip(
        &self,
        pane: &Pane,
        index: Option<usize>,
        focused: bool,
        width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme(cx);
        let crowded = pane.tabs.len() as f32 * metrics::TAB_MIN > width;
        let geometry = self.models.geometry.clone();
        let count = pane.tabs.len();
        let scroll = self.scroll[index.unwrap_or(0).min(1)].clone();
        div()
            .flex_none()
            .relative()
            .h_row()
            .w_full()
            .h(px(size::TABS))
            .bg(t.bg_chrome)
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(size::DIVIDER))
                    .bg(t.border_subtle),
            )
            .child(
                div()
                    .id(("tabs", index.unwrap_or(2)))
                    .role(Role::TabList)
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_x_scroll()
                    .when(index.is_some(), |d| d.track_scroll(&scroll))
                    .children(
                        pane.tabs
                            .iter()
                            .enumerate()
                            .map(|(i, tab)| self.tab(*tab, i == pane.active, focused, index, cx)),
                    )
                    .child(
                        // Chỗ trống sau tab cuối: bấm đúp không làm gì, chỉ để kéo thả vào cuối dải
                        div().flex_1(),
                    ),
            )
            .when_some(index.filter(|_| crowded), |d, index| {
                d.child(
                    IconButton::new(("all-tabs", index), IconName::ChevronDown, s::ALL_TABS)
                        .small()
                        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                            this.tab_list(index, event, cx)
                        })),
                )
            })
            .when_some(index, |d, index| {
                d.child(super::panes::record(geometry, index, scroll, count))
            })
    }

    fn tab(
        &self,
        tab: Tab,
        active: bool,
        focused: bool,
        pane: Option<usize>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        let title = self.models.library.read(cx).tab_title(tab.kind);
        let id = tab.id;
        let dragging = self.models.drag.read(cx).tab() == Some(id);
        let hover = t.bg_hover;
        let line = if focused { t.accent } else { t.border_control };
        let label = title.clone();
        let group = gpui::SharedString::from(format!("tab-{}", id.0));
        div()
            .id(("tab", id.0 as usize))
            .group(group.clone())
            .role(Role::Tab)
            .aria_label(title.clone())
            .aria_selected(active)
            .relative()
            .h_row()
            .flex_shrink()
            .min_w(px(metrics::TAB_MIN))
            .max_w(px(metrics::TAB_MAX))
            .h_full()
            .gap(px(space::S6))
            .pl(px(space::S12))
            .pr(px(space::S6))
            .border_r_1()
            .border_color(t.border_subtle)
            .text(text::LABEL)
            .text_color(t.text_secondary)
            .when(tab.preview, |d| d.italic())
            .when(dragging, |d| d.opacity(0.5))
            .when(active, |d| {
                d.bg(t.bg_surface)
                    .text_color(t.text_primary)
                    .medium()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top_0()
                            .h(px(metrics::TAB_LINE))
                            .bg(line),
                    )
            })
            .when(!active, |d| d.hover(move |d| d.bg(hover)))
            .when_some(pane, |d, pane| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        let source = Source::Tab {
                            pane,
                            id,
                            kind: tab.kind,
                        };
                        this.models.drag.update(cx, |drag, _| {
                            drag.press(source, label.clone(), event.position)
                        });
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, window, cx| this.close_tab(id, window, cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.models
                            .layout
                            .update(cx, |layout, cx| layout.activate(id, cx));
                        cx.emit(PanesEvent::Menu {
                            entries: tab_menu(tab),
                            at: event.position,
                        });
                    }),
                )
                .on_click(cx.listener(
                    move |this, event: &ClickEvent, window, cx| {
                        this.models.layout.update(cx, |layout, cx| {
                            layout.activate(id, cx);
                            if event.click_count() > 1 {
                                layout.keep(id, cx);
                            }
                        });
                        this.focus_active(window, cx);
                    },
                ))
            })
            .child(kind_icon(tab.kind, metrics::ICON_SM, cx))
            .child(div().flex_1().min_w_0().truncate().child(title.clone()))
            .child(
                div()
                    .flex_none()
                    .when(!active, |d| {
                        d.opacity(0.0).group_hover(group, |d| d.opacity(1.0))
                    })
                    .child(
                        IconButton::new(
                            ("close-tab", id.0 as usize),
                            IconName::X,
                            s::close_named(&title),
                        )
                        .small()
                        .no_tip()
                        .icon_size(metrics::ICON_XS)
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.close_tab(id, window, cx)),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn tab_list(&self, pane: usize, event: &ClickEvent, cx: &mut Context<Self>) {
        let layout = self.models.layout.read(cx);
        let library = self.models.library.read(cx);
        let entries = layout.panes()[pane]
            .tabs
            .iter()
            .map(|tab| {
                let icon = match tab.kind {
                    zbook_core::workspace::TabKind::Pdf(_) => IconName::FileText,
                    zbook_core::workspace::TabKind::Note(_) => IconName::NotebookPen,
                    zbook_core::workspace::TabKind::Progress => IconName::Gauge,
                };
                MenuItem::new(icon, library.tab_title(tab.kind), ActivateTab(tab.id)).into()
            })
            .collect();
        cx.emit(PanesEvent::Menu {
            entries,
            at: event.position(),
        });
    }

    fn close_tab(
        &mut self,
        id: zbook_core::workspace::TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.models
            .layout
            .update(cx, |layout, cx| layout.close(id, cx));
        self.focus_active(window, cx);
    }
}

fn tab_menu(tab: Tab) -> Vec<MenuEntry> {
    let mut menu: Vec<MenuEntry> = Vec::new();
    if tab.preview {
        menu.push(MenuItem::new(IconName::Check, s::CMD_KEEP_TAB, KeepTab).into());
        menu.push(MenuEntry::Line);
    }
    menu.extend([
        MenuItem::new(IconName::ArrowLeft, s::DROP_OPEN_LEFT, OpenTabLeft).into(),
        MenuItem::new(IconName::ArrowRight, s::DROP_OPEN_RIGHT, OpenTabRight).into(),
        MenuEntry::Line,
        MenuItem::new(IconName::X, s::CLOSE_TAB, CloseTab)
            .key(keys::CLOSE_TAB)
            .into(),
        MenuItem::new(IconName::CircleMinus, s::CLOSE_OTHER_TABS, CloseOtherTabs).into(),
    ]);
    menu
}
