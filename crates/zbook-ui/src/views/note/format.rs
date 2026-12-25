//! Thanh định dạng, hiện khi vừa bôi đen bằng chuột (NOTE-02).

use super::{NoteView, marks};
use crate::actions::{NoteLink, TextMark, keys};
use crate::strings as s;
use crate::theme::tokens::{size, space};
use crate::theme::{IconName, metrics};
use crate::ui::{IconButton, bar};
use gpui::{
    AnyElement, Bounds, Context, Focusable, InteractiveElement, IntoElement, ParentElement, Pixels,
    Styled, Window, px,
};
use gpui_kit::TestSupportExt;
use std::ops::Range;

/// Thanh đang mở cho đoạn này. Vùng chọn đổi thì thanh đóng.
pub(super) struct Bar {
    range: Range<usize>,
    /// Các kiểu đang bật.
    on: Vec<TextMark>,
    /// Hai đầu đoạn trên màn hình. Có sau khi khung hình đã vẽ xong.
    ends: Option<[Bounds<Pixels>; 2]>,
}

const BUTTONS: [(&str, IconName, &str, TextMark, Option<&str>); 5] = [
    (
        "bold",
        IconName::Bold,
        s::BOLD,
        TextMark::Bold,
        Some(keys::BOLD),
    ),
    (
        "italic",
        IconName::Italic,
        s::ITALIC,
        TextMark::Italic,
        Some(keys::ITALIC),
    ),
    (
        "strike",
        IconName::Strikethrough,
        s::STRIKE,
        TextMark::Strike,
        None,
    ),
    (
        "code",
        IconName::Code,
        s::CODE,
        TextMark::Code,
        Some(keys::CODE),
    ),
    (
        "math",
        IconName::Sigma,
        s::MATH,
        TextMark::Math,
        Some(keys::MATH),
    ),
];

impl NoteView {
    /// Nhả chuột, ở trong hay ngoài ghi chú. Chọn bằng bàn phím rồi bấm chuột ở chỗ khác thì không phải bôi đen.
    pub(super) fn released(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(before) = self.pressed.take() else {
            return;
        };
        // Trình soạn chốt vùng chọn ở chính lần nhả này, nên chờ nó xong
        cx.defer_in(window, move |this, _, cx| {
            // Bấm mũi tên gập, kéo tay nắm: vùng chọn còn nguyên thì không phải bôi đen
            if this.editor.read(cx).selection() != before {
                this.chosen(cx);
            }
        });
    }

    /// Vừa bôi đen xong. Chọn bằng bàn phím thì tay đang ở phím tắt, thanh chỉ che chữ.
    fn chosen(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let range = editor.selection();
        if editor.is_composing() {
            return;
        }
        if let Some(on) = marks::active(editor.text(), &range) {
            let ends = None;
            self.format = Some(Bar { range, on, ends });
            cx.notify();
        }
    }

    pub(super) fn follow_format(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let gone = |bar: &mut Bar| bar.range != editor.selection() || editor.is_composing();
        if self.format.take_if(gone).is_some() {
            cx.notify();
        }
    }

    /// Bật hoặc tắt một kiểu. Chưa chọn chữ nào thì chỉ công thức có chỗ để viết.
    pub(super) fn format(&mut self, mark: TextMark, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let range = editor.selection();
        if editor.is_composing() {
            return;
        }
        if range.is_empty() {
            if mark == TextMark::Math {
                self.wrap(range, |_| ("$$".into(), 1), cx);
            }
            return;
        }
        let Some(new) = marks::toggle(editor.text(), range, mark) else {
            return;
        };
        let open = self.format.is_some();
        let formula = mark == TextMark::Math && new.text.starts_with('$');
        self.editor.update(cx, |editor, cx| {
            let end = new.range.start + new.text.len();
            editor.replace_range(new.range, &new.text, cx);
            if formula {
                // Con trỏ ra ngoài thì công thức mới hiện thành hình
                editor.set_cursor(end, cx);
            } else {
                editor.set_selection(new.selection.clone(), cx);
            }
        });
        if open && !formula {
            self.chosen(cx);
        }
    }

    /// Sau khi khung hình vẽ xong: lúc này mới biết đoạn chọn nằm ở đâu.
    pub(super) fn place_format(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = &mut self.format else { return };
        let editor = self.editor.read(cx);
        let edge = |at: usize| editor.bounds_for_offset(at);
        let ends = edge(bar.range.start)
            .zip(edge(bar.range.end))
            .map(<[_; 2]>::from);
        if bar.ends != ends {
            bar.ends = ends;
            cx.notify();
        }
    }

    pub(super) fn format_bar(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let (on, mut ends) = self.format.as_ref().and_then(|b| Some((&b.on, b.ends?)))?;
        let editor = self.editor.read(cx);
        if !editor.focus_handle(cx).is_focused(window) {
            return None;
        }
        let page = self.scroll.bounds();
        let buttons = BUTTONS.len() as f32 + 1.0;
        let width = buttons * (size::BUTTON + space::S2) - space::S2 + metrics::BAR_PAD * 2.0;
        for end in &mut ends {
            end.origin -= page.origin;
        }
        // Mép trái của thanh ngang đầu đoạn chọn
        ends[0].size.width = px(width);
        let tall = size::BUTTON + metrics::BAR_PAD * 2.0;
        let pane = (f32::from(page.size.width), f32::from(page.size.height));
        let at = bar::place(ends, (width, tall), pane);
        let view = cx.entity();
        let mut buttons: Vec<_> = BUTTONS
            .map(|(id, icon, label, mark, key)| {
                let view = view.clone();
                let button = IconButton::new(id, icon, label)
                    .on(on.contains(&mark))
                    .on_click(move |_, _, cx| view.update(cx, |this, cx| this.format(mark, cx)));
                match key {
                    Some(key) => button.key(key),
                    None => button,
                }
                .into_any_element()
            })
            .into();
        let link = IconButton::new("link", IconName::Link2, s::LINK)
            .key(keys::LINK)
            .on_click(move |_, window, cx| {
                view.update(cx, |this, cx| this.insert_link(&NoteLink, window, cx))
            });
        buttons.insert(BUTTONS.len() - 1, link.into_any_element());
        Some(
            bar::bar("format-bar", s::FORMAT_BAR, cx)
                .left(at.x)
                .top(at.y)
                // Bàn phím ở lại trình soạn
                .capture_any_mouse_down(|_, window, _| window.prevent_default())
                .children(buttons)
                .test_support()
                .into_any_element(),
        )
    }
}
