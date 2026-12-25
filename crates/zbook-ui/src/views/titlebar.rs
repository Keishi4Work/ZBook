use crate::actions::{
    OpenLibrary, OpenSettings, QuickOpen, Quit, SwitchProject, ToggleSidebar, ToggleSplit, keys,
};
use crate::model::Models;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{IconButton, KeepFocus, Wood, icon, wood};
use gpui::{
    Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, WindowControlArea, accesskit::Role, div,
    prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;

/// Thanh tiêu đề 36 px, tự vẽ trên mọi hệ điều hành.
pub struct TitleBar {
    models: Models,
    /// Vẽ nút cửa sổ; tắt khi hệ điều hành đã tự vẽ.
    controls: bool,
    pub project_menu_open: bool,
    /// Sidebar đang thấy, kể cả khi hiện nổi.
    pub side_shown: bool,
}

impl TitleBar {
    pub fn new(models: Models, controls: bool, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.layout, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.prefs, |_, _, cx| cx.notify()).detach();
        Self {
            models,
            controls,
            project_menu_open: false,
            side_shown: true,
        }
    }

    fn control(
        &self,
        id: &'static str,
        name: IconName,
        icon_size: f32,
        label: &'static str,
        area: WindowControlArea,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme(cx);
        let close = matches!(area, WindowControlArea::Close);
        let (hover, danger) = (t.bg_hover, t.danger_soft);
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .occlude()
            .h_row()
            .justify_center()
            .w(px(metrics::WINDOW_BUTTON_W))
            .h_full()
            .hover(move |d| d.bg(if close { danger } else { hover }))
            .when(cfg!(windows), |d| d.window_control_area(area))
            .when(!cfg!(windows), |d| {
                let models = self.models.clone();
                d.on_click(move |_, window, cx| match area {
                    WindowControlArea::Min => window.minimize_window(),
                    WindowControlArea::Close => models.dispatch(Quit, window, cx),
                    _ => window.zoom_window(),
                })
            })
            .child(icon(name, icon_size, t.text_secondary))
    }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let library = self.models.library.read(cx);
        let project = library.current.as_ref().map(|p| p.summary.name.clone());
        let (split, home) = {
            let layout = self.models.layout.read(cx);
            (
                layout.is_split() && !layout.shows_home(),
                layout.shows_home(),
            )
        };
        let side = self.side_shown;
        let has_project = project.is_some();
        // Lần đầu, trang chủ đã có đủ nút tạo và mở project
        let has_any = has_project || !library.projects.is_empty();
        let maximized = window.is_maximized();

        let go = |models: &Models, action: fn(&Models, &mut Window, &mut gpui::App)| {
            let models = models.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut gpui::App| {
                action(&models, window, cx)
            }
        };

        let home_button = div().occlude().child(
            IconButton::new("library", IconName::House, s::LIBRARY)
                .key(keys::LIBRARY)
                .on(!has_project)
                .on_click(go(&self.models, |m, w, cx| m.dispatch(OpenLibrary, w, cx))),
        );

        let project_button = {
            let label = project.unwrap_or_else(|| s::PICK_PROJECT.into());
            let hover = t.bg_hover;
            let ring = t.focus_ring();
            div()
                .id("project")
                .test_support()
                .role(Role::Button)
                .aria_label(s::CHANGE_PROJECT)
                .aria_expanded(self.project_menu_open)
                .occlude()
                .tab_index(0)
                .keep_focus()
                .h_row()
                .min_w_0()
                .gap(px(space::S6))
                .h(px(size::BUTTON))
                .px(px(space::S8))
                .rounded(px(radius::CONTROL))
                .text(text::UI)
                .semibold()
                .when(self.project_menu_open, |d| d.bg(hover))
                .hover(move |d| d.bg(hover))
                .focus_visible(move |d| d.shadow(ring))
                .on_click(go(&self.models, |m, w, cx| {
                    m.dispatch(SwitchProject, w, cx)
                }))
                .child(icon(IconName::Library, size::ICON, t.accent))
                .child(div().min_w_0().truncate().child(label))
                .child(icon(
                    IconName::ChevronDown,
                    metrics::ICON_SM,
                    t.text_primary,
                ))
        };

        let omni = {
            let ring = t.focus_ring();
            let border = t.border_subtle;
            div()
                .id("omni")
                .test_support()
                .role(Role::Button)
                .aria_label(s::OMNI)
                .occlude()
                .tab_index(0)
                .keep_focus()
                .h_row()
                .justify_center()
                .gap(px(space::S8))
                .w(px(metrics::OMNI_W))
                .min_w_0()
                .h(px(metrics::OMNI_H))
                .px(px(space::S8))
                .rounded(px(radius::CONTROL))
                .bg(t.bg_sunken)
                .shadow(crate::ui::wood::carved(cx))
                .border_1()
                .border_color(gpui::transparent_black())
                .text(text::LABEL)
                .text_color(t.text_secondary)
                .hover(move |d| d.border_color(border))
                .focus_visible(move |d| d.shadow(ring))
                .on_click(go(&self.models, |m, w, cx| m.dispatch(QuickOpen, w, cx)))
                .child(icon(IconName::Search, metrics::ICON_SM, t.text_secondary))
                .child(div().min_w_0().truncate().child(s::OMNI))
                .child(
                    div()
                        .flex_none()
                        .text(text::SMALL)
                        .text_color(t.text_tertiary)
                        .child(crate::actions::key_label(keys::QUICK_OPEN)),
                )
        };

        let toggles = div()
            .h_row()
            .occlude()
            .gap(px(space::S2))
            // Trang chủ không có sidebar để ẩn hay pane để chia, và nút Cài đặt nằm ở chân sidebar
            .when(!has_project, |d| {
                d.child(
                    IconButton::new("library-settings", IconName::Settings, s::SETTINGS)
                        .on_click(go(&self.models, |m, w, cx| m.dispatch(OpenSettings, w, cx))),
                )
            })
            .when(has_project, |d| {
                d.child(
                    IconButton::new("toggle-sidebar", IconName::PanelLeft, s::TOGGLE_SIDEBAR)
                        .key(keys::SIDEBAR)
                        .quiet()
                        .on(side)
                        .on_click(go(&self.models, |m, w, cx| {
                            m.dispatch(ToggleSidebar, w, cx)
                        })),
                )
                .child(
                    IconButton::new("toggle-split", IconName::Columns2, s::TOGGLE_SPLIT)
                        .key(keys::SPLIT)
                        .quiet()
                        .on(split)
                        .disabled(home)
                        .on_click(go(&self.models, |m, w, cx| m.dispatch(ToggleSplit, w, cx))),
                )
            });

        let controls = (self.controls && !cfg!(target_os = "macos")).then(|| {
            let (max_icon, max_label) = if maximized {
                (IconName::Copy, s::RESTORE)
            } else {
                (IconName::Square, s::MAXIMIZE)
            };
            div()
                .h_row()
                .h_full()
                .ml(px(space::S8 + space::S2))
                .child(self.control(
                    "minimize",
                    IconName::Minus,
                    metrics::ICON_SM,
                    s::MINIMIZE,
                    WindowControlArea::Min,
                    cx,
                ))
                .child(self.control(
                    "maximize",
                    max_icon,
                    metrics::ICON_XS,
                    max_label,
                    WindowControlArea::Max,
                    cx,
                ))
                .child(self.control(
                    "close",
                    IconName::X,
                    size::ICON,
                    s::CLOSE,
                    WindowControlArea::Close,
                    cx,
                ))
        });
        let trailing = if controls.is_some() { 0.0 } else { space::S8 };

        div()
            .id("titlebar")
            .relative()
            .size_full()
            .h_row()
            .gap(px(space::S16))
            .pl(px(if cfg!(target_os = "macos") {
                metrics::TRAFFIC_LIGHTS
            } else {
                space::S8
            }))
            .pr(px(trailing))
            .bg(t.bg_chrome)
            .children(wood(Wood::Beam, cx))
            .border_b_1()
            .border_color(t.border_subtle)
            .window_control_area(WindowControlArea::Drag)
            .when(!cfg!(windows), |d| {
                d.on_mouse_down(MouseButton::Left, |event, window, _| {
                    if event.click_count == 2 {
                        window.zoom_window();
                    } else {
                        window.start_window_move();
                    }
                })
            })
            .child(
                div()
                    .h_row()
                    .flex_1()
                    .min_w_0()
                    .gap(px(space::S2))
                    .when(has_any, |d| d.child(home_button).child(project_button)),
            )
            .when(has_project, |d| d.child(omni))
            .child(
                div()
                    .h_row()
                    .flex_1()
                    .h_full()
                    .justify_end()
                    .child(toggles)
                    .children(controls),
            )
    }
}
