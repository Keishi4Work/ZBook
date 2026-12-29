//! Mảnh giao diện dùng lại ở nhiều view. Tên theo `design/zb.py`.

pub mod bar;
pub mod button;
pub mod check;
pub mod field;
pub mod glow;
pub mod icon;
pub mod menu;
pub mod meter;
pub mod switch;
pub mod text;
pub mod wood;

pub use button::{Button, IconButton};
pub use check::check_box;
pub use field::field;
pub use glow::Glow;
pub use icon::{icon, kind_icon, spinner};
pub use menu::{MenuEntry, MenuItem, menu_list};
pub use meter::{progress, read_map, read_map_tall, ring};
pub use switch::{Tone, switch, tag};
pub use text::{Tip, group_title, hint, kbd, link, marked, segmented, segments};
pub use wood::{Wood, wood, wood_cut};

/// Nút trên khung (tiêu đề, sidebar): bấm chuột không lấy bàn phím khỏi tài liệu đang đọc. Vẫn tới được bằng Tab.
pub trait KeepFocus: gpui::InteractiveElement {
    fn keep_focus(self) -> Self {
        self.on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
            window.prevent_default()
        })
    }
}

impl<T: gpui::InteractiveElement> KeepFocus for T {}
