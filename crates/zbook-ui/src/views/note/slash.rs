//! Menu `/` để đổi kiểu của khối đang viết (NOTE-12). Bàn phím ở lại trình soạn; gõ tiếp là lọc.

use super::{NoteView, edits};
use crate::actions::ListConfirm;
use crate::strings as s;
use crate::theme::tokens::{size, space};
use crate::theme::{IconName, metrics};
use crate::ui::KeepFocus;
use crate::ui::menu::{MenuEntry, MenuItem, float, menu_list};
use edits::Block;
use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, ParentElement, Pixels,
    StatefulInteractiveElement, Styled, accesskit::Role, px,
};
use zbook_core::text::normalize::{Form, normalize_str};
use zorite_editor::EditorState;

struct Kind {
    block: Block,
    icon: IconName,
    label: &'static str,
    /// Dấu markdown tương ứng.
    mark: &'static str,
    /// Tên khác để lọc, không dấu.
    names: &'static [&'static str],
}

const fn kind(
    block: Block,
    icon: IconName,
    label: &'static str,
    mark: &'static str,
    names: &'static [&'static str],
) -> Kind {
    Kind {
        block,
        icon,
        label,
        mark,
        names,
    }
}

const KINDS: [Kind; 8] = [
    kind(
        Block::Heading(1),
        IconName::Heading1,
        s::HEADING_1,
        "#",
        &["h1"],
    ),
    kind(
        Block::Heading(2),
        IconName::Heading2,
        s::HEADING_2,
        "##",
        &["h2"],
    ),
    kind(
        Block::Heading(3),
        IconName::Heading3,
        s::HEADING_3,
        "###",
        &["h3"],
    ),
    kind(Block::List, IconName::List, s::BULLETS, "-", &["list"]),
    kind(
        Block::Todo,
        IconName::SquareCheck,
        s::TODO,
        "[ ]",
        &["todo"],
    ),
    kind(Block::Quote, IconName::TextQuote, s::QUOTE, ">", &["quote"]),
    kind(Block::Code, IconName::Code, s::CODE_BLOCK, "```", &[]),
    kind(
        Block::Math,
        IconName::Sigma,
        s::MATH_BLOCK,
        "$$",
        &["math", "latex"],
    ),
];

/// Các mục có một từ bắt đầu bằng chữ đã gõ, không cần dấu.
fn matching(typed: &str) -> Vec<&'static Kind> {
    // Dấu cách ngay sau `/` là đang viết phép chia hay "và/hoặc", không phải tìm mục
    if typed.starts_with(char::is_whitespace) {
        return Vec::new();
    }
    let typed = normalize_str(typed, Form::Fold);
    let hit = |kind: &&Kind| {
        let label = format!(" {}", normalize_str(kind.label, Form::Fold));
        label.contains(&format!(" {typed}")) || kind.names.iter().any(|n| n.starts_with(&typed))
    };
    KINDS.iter().filter(hit).collect()
}

pub(super) struct Slash {
    /// Vị trí của dấu `/`, theo byte.
    start: usize,
    /// Số byte sau con trỏ lúc mở. Khác đi là con trỏ đã đi qua chữ có sẵn, mà chữ đó không phải chữ lọc.
    after: usize,
    /// Mục đang chọn, trong các mục khớp.
    on: usize,
    /// Dấu `/` ở đâu trên màn hình. Có sau khi khung hình có dấu đó đã vẽ xong.
    at: Option<Bounds<Pixels>>,
}

impl Slash {
    /// Chữ đã gõ để lọc. `None`: con trỏ đã ra khỏi đó.
    fn typed<'a>(&self, editor: &'a EditorState) -> Option<&'a str> {
        let (text, caret) = (editor.text(), editor.cursor());
        let typed = edits::menu_filter(text, self.start, caret)?;
        // Đang ghép dấu thì con trỏ có thể đứng giữa phần đang ghép
        let there = editor.is_composing() || text.len() - caret == self.after;
        (there && editor.selection().is_empty()).then_some(typed)
    }
}

impl NoteView {
    /// Gọi sau mỗi lần chữ hoặc con trỏ đổi. `typed`: vừa gõ thêm chữ.
    pub(super) fn follow_slash(&mut self, typed: bool, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let (text, caret) = (editor.text(), editor.cursor());
        let composing = editor.is_composing();
        match &mut self.slash {
            None if typed && !composing && editor.last_edit_was_keystroke() => {
                if edits::opens_menu(text, caret) {
                    self.slash = Some(Slash {
                        start: caret - 1,
                        after: text.len() - caret,
                        on: 0,
                        at: None,
                    });
                    cx.notify();
                }
            }
            None => {}
            Some(slash) => {
                let left = slash.typed(editor);
                let found = left.map_or(0, |typed| matching(typed).len());
                // Đang ghép dấu thì chữ còn đổi: chưa đóng vội
                if found == 0 && !(composing && left.is_some()) {
                    self.slash = None;
                } else {
                    slash.on = slash.on.min(found.saturating_sub(1));
                }
                cx.notify();
            }
        }
    }

    fn slash_found(&self, cx: &Context<Self>) -> Vec<&'static Kind> {
        let typed = (self.slash.as_ref()).and_then(|slash| slash.typed(self.editor.read(cx)));
        typed.map(matching).unwrap_or_default()
    }

    pub(super) fn close_slash(&mut self, cx: &mut Context<Self>) {
        if self.slash.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn move_slash(&mut self, by: isize, cx: &mut Context<Self>) {
        let len = self.slash_found(cx).len() as isize;
        if let Some(slash) = &mut self.slash
            && len > 0
        {
            slash.on = (slash.on as isize + by).rem_euclid(len) as usize;
            cx.notify();
        }
    }

    pub(super) fn choose_slash(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        let found = self.slash_found(cx);
        let Some(slash) = self.slash.take() else {
            return;
        };
        cx.notify();
        let Some(kind) = found.get(index.unwrap_or(slash.on)) else {
            return;
        };
        self.editor.update(cx, |editor, cx| {
            let typed = slash.start..editor.cursor();
            let (line, with, caret) = edits::set_block(editor.text(), typed, kind.block);
            editor.replace_range(line, &with, cx);
            editor.set_cursor(caret, cx);
        });
    }

    /// Sau khi khung hình vẽ xong: lúc này mới biết dấu `/` nằm ở đâu.
    pub(super) fn place_slash(&mut self, cx: &mut Context<Self>) {
        let Some(slash) = &mut self.slash else { return };
        let at = self.editor.read(cx).bounds_for_offset(slash.start);
        if slash.at != at {
            slash.at = at;
            cx.notify();
        }
    }

    pub(super) fn slash_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let slash = self.slash.as_ref()?;
        let at = slash.at?;
        let found = self.slash_found(cx);
        if found.is_empty() {
            return None;
        }
        let entries: Vec<MenuEntry> = (found.iter())
            .map(|k| {
                MenuItem::new(k.icon, k.label, ListConfirm)
                    .meta(k.mark)
                    .into()
            })
            .collect();
        let page = self.scroll.bounds();
        let height = px(size::ROW * found.len() as f32 + space::S4 * 2.0);
        let gap = px(space::S4);
        let below = at.bottom() - page.top() + gap;
        // Sát đáy pane thì mở lên trên dòng
        let top = if below + height <= page.size.height {
            below
        } else {
            (at.top() - page.top() - gap - height).max(gap)
        };
        let room = page.size.width - px(metrics::SLASH_W) - gap;
        let left = (at.left() - page.left()).min(room).max(gap);
        let (hover, choose) = (cx.weak_entity(), cx.weak_entity());
        let rows = menu_list(
            &entries,
            Some(slash.on),
            cx,
            move |index, _, cx| {
                let on = |this: &mut Self, cx: &mut Context<Self>| {
                    if let Some(slash) = this.slash.as_mut().filter(|s| s.on != index) {
                        slash.on = index;
                        cx.notify();
                    }
                };
                hover.update(cx, on).ok();
            },
            move |index, _, cx| {
                let done = choose.update(cx, |this, cx| this.choose_slash(Some(index), cx));
                done.ok();
            },
        );
        Some(
            float(cx)
                .id("slash")
                .role(Role::Menu)
                .aria_label(s::SLASH_MENU)
                .keep_focus()
                .absolute()
                .left(left)
                .top(top)
                .w(px(metrics::SLASH_W))
                .p(px(space::S4))
                .occlude()
                .children(rows),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_without_marks() {
        let labels = |typed: &str| {
            let found = matching(typed).into_iter();
            found.map(|k| k.label).collect::<Vec<_>>()
        };
        assert_eq!(labels("").len(), 8);
        assert_eq!(labels("tieu").len(), 3);
        assert_eq!(labels("Tiêu đề 2"), [s::HEADING_2]);
        assert_eq!(labels("de"), [s::HEADING_1, s::HEADING_2, s::HEADING_3]);
        assert_eq!(labels("viec"), [s::TODO]);
        assert_eq!(labels("cong thuc"), [s::MATH_BLOCK]);
        assert_eq!(labels("todo"), [s::TODO]);
        assert_eq!(labels("h3"), [s::HEADING_3]);
        for none in [" ", " 4", "xyz", "rich"] {
            assert_eq!(labels(none), [""; 0], "{none:?}");
        }
    }
}
