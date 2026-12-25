//! Đích thả của đoạn PDF đang kéo: các khe giữa hai khối của ghi chú (NOTE-04).

use super::{NoteView, edits};
use crate::model::drag::NoteArea;
use crate::theme::tokens::space;
use gpui::{App, Context, Element, Pixels, Styled, Window, canvas, px};
use zorite_editor::EditorState;

impl NoteView {
    /// Ghi các khe cho lớp kéo, sau khi trình soạn vẽ xong nên biết dòng nào đang ở đâu.
    pub(super) fn drop_gaps(&self, cx: &Context<Self>) -> Option<impl Element + use<>> {
        if !self.models.drag.read(cx).quoting() {
            return None;
        }
        let (editor, scroll) = (self.editor.clone(), self.scroll.clone());
        let (geometry, note, view) = (self.models.geometry.clone(), self.note, cx.entity_id());
        let paint = move |_, (), _: &mut Window, cx: &mut App| {
            let editor = editor.read(cx);
            let area = editor.painted_bounds().map(|column| NoteArea {
                note,
                view,
                scroll,
                left: column.left(),
                width: column.size.width,
                gaps: gaps(editor),
            });
            let mut geometry = geometry.borrow_mut();
            let (old, new) = (&geometry.note, &area);
            let still = matches!((old, new), (Some(old), Some(new)) if old.agrees(new));
            geometry.note = area;
            if let Some(layer) = geometry.layer.filter(|_| !still) {
                cx.defer(move |cx| App::notify(cx, layer));
            }
        };
        Some(canvas(|_, _, _| (), paint).absolute().size_full())
    }
}

/// Tung độ của vạch ở từng khe, theo lần vẽ gần nhất.
fn gaps(editor: &EditorState) -> Vec<(Pixels, usize)> {
    let text = editor.text();
    let near = px(space::S6);
    let line = |gap: edits::Gap| {
        let next = gap.next.and_then(|at| editor.offset_screen_top(at));
        let above = if gap.at == 0 {
            None
        } else if gap.at < text.len() {
            editor.offset_screen_top(gap.at + 1)
        } else {
            editor.painted_bounds().map(|b| b.bottom())
        };
        let y = match (above, next) {
            (Some(above), Some(next)) => above + (next - above) / 2.0,
            (Some(above), None) => above + near,
            (None, Some(next)) => next - near,
            (None, None) => editor.painted_bounds()?.top(),
        };
        Some((y, gap.at))
    };
    edits::gaps(text).into_iter().filter_map(line).collect()
}
