use super::icon::icon;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, theme};
use gpui::{
    Action, App, ClickEvent, Div, InteractiveElement, IntoElement, MouseDownEvent, ParentElement,
    Pixels, Point, SharedString, Stateful, StatefulInteractiveElement, Styled, Window,
    accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::base::ObservedElement;
use std::rc::Rc;

/// Một dòng trong menu. Chọn là gửi action có tên, nên bàn phím và chuột đi cùng một đường.
pub struct MenuItem {
    /// `None`: chừa chỗ trống để chữ thẳng hàng.
    pub icon: Option<IconName>,
    pub label: SharedString,
    /// Phím tắt hoặc cách bấm tương đương.
    pub meta: Option<SharedString>,
    pub danger: bool,
    pub action: Box<dyn Action>,
}

impl MenuItem {
    pub fn new(icon: IconName, label: impl Into<SharedString>, action: impl Action) -> Self {
        Self {
            icon: Some(icon),
            label: label.into(),
            meta: None,
            danger: false,
            action: Box::new(action),
        }
    }

    /// Mục trong nhóm chọn một: đang chọn thì có dấu tích.
    pub fn choice(on: bool, label: impl Into<SharedString>, action: impl Action) -> Self {
        Self {
            icon: on.then_some(IconName::Check),
            ..Self::new(IconName::Check, label, action)
        }
    }

    pub fn key(self, binding: &str) -> Self {
        self.meta(crate::actions::key_label(binding))
    }

    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

pub enum MenuEntry {
    Item(MenuItem),
    Line,
}

impl From<MenuItem> for MenuEntry {
    fn from(item: MenuItem) -> Self {
        Self::Item(item)
    }
}

pub fn menu_line(cx: &App) -> Div {
    div()
        .h(px(size::DIVIDER))
        .my(px(space::S4))
        .mx(px(space::S8))
        .bg(theme(cx).border_subtle)
}

/// Khung chung của một dòng menu.
pub fn menu_row(
    id: usize,
    label: SharedString,
    on: bool,
    cx: &App,
) -> ObservedElement<Stateful<Div>> {
    let hover = theme(cx).bg_hover;
    div()
        .id(("menu", id))
        .test_support()
        .role(Role::MenuItem)
        .aria_label(label)
        .h_row()
        .gap(px(space::S8))
        .w_full()
        .h(px(size::ROW))
        .px(px(space::S8))
        .rounded(px(radius::ROW))
        .when(on, |d| d.bg(hover))
}

/// Danh sách dòng menu. `on` đếm riêng các dòng chọn được.
pub fn menu_list(
    entries: &[MenuEntry],
    on: Option<usize>,
    cx: &App,
    hover: impl Fn(usize, &mut Window, &mut App) + 'static,
    choose: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Vec<gpui::AnyElement> {
    let t = theme(cx);
    let (hover, choose) = (Rc::new(hover), Rc::new(choose));
    let mut index = 0;
    entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Line => menu_line(cx).into_any_element(),
            MenuEntry::Item(item) => {
                let at = index;
                index += 1;
                let (hover, choose) = (hover.clone(), choose.clone());
                let (color, ink) = if item.danger {
                    (t.danger, t.danger)
                } else {
                    (t.text_primary, t.text_primary)
                };
                menu_row(at, item.label.clone(), on == Some(at), cx)
                    .text_color(color)
                    .on_mouse_move(move |_, window, cx| hover(at, window, cx))
                    .on_click(move |_, window, cx| choose(at, window, cx))
                    .child(match item.icon {
                        Some(name) => icon(name, size::ICON, ink).into_any_element(),
                        None => div().flex_none().size(px(size::ICON)).into_any_element(),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(item.label.clone()),
                    )
                    .children(item.meta.clone().map(|meta| {
                        div()
                            .flex_none()
                            .text(text::SMALL)
                            .text_color(t.text_tertiary)
                            .child(meta)
                    }))
                    .into_any_element()
            }
        })
        .collect()
}

pub fn menu_len(entries: &[MenuEntry]) -> usize {
    entries
        .iter()
        .filter(|e| matches!(e, MenuEntry::Item(_)))
        .count()
}

/// Dòng thứ `index` trong các dòng chọn được.
pub fn menu_action(entries: &[MenuEntry], index: usize) -> Option<Box<dyn Action>> {
    entries
        .iter()
        .filter_map(|e| match e {
            MenuEntry::Item(item) => Some(item),
            MenuEntry::Line => None,
        })
        .nth(index)
        .map(|item| item.action.boxed_clone())
}

/// Cú bấm ra ngoài vừa đóng một menu.
#[derive(Default)]
pub struct Shut(Option<Point<Pixels>>);

impl Shut {
    pub fn by(press: &MouseDownEvent) -> Self {
        Self(Some(press.position))
    }

    /// Cú bấm này vừa đóng menu, nên nút mở menu không được mở lại nó.
    pub fn take(&mut self, click: &ClickEvent) -> bool {
        let shut = self.0.take();
        matches!(click, ClickEvent::Mouse(click) if Some(click.down.position) == shut)
    }
}

/// Nền thẻ nổi: menu, bảng mở nhanh, hộp thoại.
pub fn float(cx: &App) -> Div {
    let t = theme(cx);
    div()
        .bg(t.bg_raised)
        .rounded(px(radius::CARD))
        .shadow(t.float_shadow())
        .text_color(t.text_primary)
}
