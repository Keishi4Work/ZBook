//! Khối trích vừa được đưa tới từ dấu ở lề PDF: sáng viền một lúc (docs/ui/note.md, "Đi lại giữa ghi chú và nguồn").

use super::{NoteView, edits};
use crate::model::search::QuotePlace;
use crate::theme::tokens::radius;
use crate::theme::{metrics, theme};
use crate::ui::Glow;
use gpui::{
    App, BorderStyle, Bounds, Context, Element, Pixels, Styled, Window, canvas, point, px, quad,
};
use std::ops::Range;
use zorite_editor::EditorState;

pub(super) struct Flash {
    /// Khoảng byte của khối trích. Chữ đổi thì bỏ cả dấu sáng.
    block: Range<usize>,
    /// Đã đưa vào vùng nhìn.
    shown: bool,
    glow: Glow,
    strength: f32,
}

impl NoteView {
    pub(super) fn flash_quote(&mut self, quote: QuotePlace, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text();
        self.flash = edits::quote_block(text, &quote.link, quote.line).map(|block| Flash {
            block,
            shown: false,
            glow: Glow::default(),
            strength: 1.0,
        });
        cx.notify();
    }

    /// Còn phải cuộn tới khối trích sau khi khung hình này vẽ xong.
    pub(super) fn flash_waits(&self) -> bool {
        self.flash.as_ref().is_some_and(|f| !f.shown)
    }

    /// `true`: vừa lo xong chỗ cuộn. Khối đang thấy cả rồi thì không cuộn.
    pub(super) fn show_flash(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(flash) = self.flash.as_mut().filter(|f| !f.shown) else {
            return false;
        };
        let Some(block) = rows(self.editor.read(cx), &flash.block) else {
            return false;
        };
        flash.shown = true;
        let view = self.scroll.bounds();
        if block.top() < view.top() || block.bottom() > view.bottom() {
            let want = view.top() + view.size.height * metrics::NOTE_FOUND_AT;
            self.scroll_by(want - block.top(), cx);
        }
        cx.notify();
        true
    }

    /// Gọi một lần mỗi khung hình.
    pub(super) fn advance_flash(&mut self, window: &Window, cx: &Context<Self>) {
        let Some(flash) = self.flash.as_mut().filter(|f| f.shown) else {
            return;
        };
        let now = cx.background_executor().now();
        flash.glow.start(now);
        let Some(strength) = flash.glow.strength(now, cx.reduce_motion()) else {
            self.flash = None;
            return;
        };
        flash.strength = strength;
        let this = cx.weak_entity();
        window.on_next_frame(move |_, cx| {
            this.update(cx, |_, cx| cx.notify()).ok();
        });
    }

    /// Vẽ sau trình soạn trong cùng khung hình nên biết khối đang ở đâu.
    pub(super) fn flash_layer(&self) -> Option<impl Element + use<>> {
        let flash = self.flash.as_ref().filter(|f| f.shown)?;
        let (editor, block, strength) = (self.editor.clone(), flash.block.clone(), flash.strength);
        let paint = move |_, (), window: &mut Window, cx: &mut App| {
            let Some(rows) = rows(editor.read(cx), &block) else {
                return;
            };
            let accent = theme(cx).accent;
            window.paint_quad(quad(
                rows.dilate(px(metrics::FLASH_LINE)),
                px(radius::ROW),
                accent.opacity(metrics::FLASH_TINT * strength),
                px(metrics::FLASH_LINE),
                accent.opacity(strength),
                BorderStyle::Solid,
            ));
        };
        Some(canvas(|_, _, _| (), paint).absolute().size_full())
    }
}

/// Các dòng của khối, theo lần vẽ gần nhất.
fn rows(editor: &EditorState, block: &Range<usize>) -> Option<Bounds<Pixels>> {
    let whole = editor.painted_bounds()?;
    let top = editor.offset_screen_top(block.start)?;
    let bottom = if block.end < editor.text().len() {
        editor.offset_screen_top(block.end + 1)?
    } else {
        whole.bottom()
    };
    Some(Bounds::from_corners(
        point(whole.left(), top),
        point(whole.right(), bottom),
    ))
}
