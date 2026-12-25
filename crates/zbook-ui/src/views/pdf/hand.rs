//! Bàn tay: kéo trang bằng chuột thay vì chọn chữ, cho lúc trang rộng hơn pane.

use super::PdfView;
use crate::theme::tokens::motion;
use gpui::{Context, MouseButton, MouseMoveEvent, Pixels, Point};

/// Lần nhấn chuột đang giữ trang.
pub(super) struct Hold {
    from: Point<Pixels>,
    /// Đã rê quá ngưỡng. Chưa thì nhả ra vẫn tính là bấm.
    moved: bool,
}

impl PdfView {
    pub fn has_hand(&self) -> bool {
        self.hand
    }

    pub fn toggle_hand(&mut self, cx: &mut Context<Self>) {
        self.hand = !self.hand;
        cx.notify();
    }

    pub(super) fn hold(&mut self, at: Point<Pixels>) {
        self.held = Some(Hold {
            from: at,
            moved: false,
        });
    }

    /// Trang đi theo tay cả khi con trỏ đã ra ngoài pane.
    pub(super) fn haul(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(held) = &mut self.held else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            // Đã thả chuột ở ngoài cửa sổ.
            self.held = None;
            return cx.notify();
        }
        let at = event.position;
        held.moved |= (at - held.from).magnitude() >= f64::from(motion::DRAG_THRESHOLD);
        if !held.moved {
            return;
        }
        let by = at - std::mem::replace(&mut self.pointer, at);
        self.pan += f64::from(f32::from(by.x));
        self.scroll_by(-f64::from(f32::from(by.y)), cx);
    }

    /// Nhả trang ra. `Some(true)`: chỉ bấm chứ không kéo. `None`: không giữ trang.
    pub(super) fn let_go(&mut self) -> Option<bool> {
        self.held.take().map(|held| !held.moved)
    }
}
