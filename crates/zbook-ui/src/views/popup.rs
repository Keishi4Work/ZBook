//! Lớp nổi: mỗi lúc chỉ có một. `Shell` giữ focus cũ và trả lại khi đóng.

use gpui::{DismissEvent, EventEmitter, Focusable, Pixels, Point, Render};

pub trait Popup: Render + Focusable + EventEmitter<DismissEvent> {}

impl<T: Render + Focusable + EventEmitter<DismissEvent>> Popup for T {}

/// Đặt ở đâu và nền phía sau thế nào.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Menu cạnh con trỏ, tự lùi vào trong cửa sổ.
    At(Point<Pixels>),
    /// Dưới nút project.
    TitleLeft,
    /// Trên thanh trạng thái, `left` tính từ mép trái cửa sổ, `up` là phần nhích thêm lên trên.
    Foot { left: f32, up: f32 },
    /// Giữa, sát thanh tiêu đề.
    Top,
    /// Hộp thoại có nền tối, cách đỉnh một khoảng.
    Modal { top: Option<f32> },
}
