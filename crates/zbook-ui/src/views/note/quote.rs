//! Đoạn trích PDF trong ghi chú: chèn vào, mời viết lại, và bấm liên kết để về nguồn (NOTE-04, NOTE-05).

use super::{Load, NoteView, SaveState, edits};
use crate::actions::{OpenQuoteSource, ShowError};
use crate::strings as s;
use crate::theme::{TextStep, theme};
use crate::views::placeholder::QuoteAt;
use gpui::{App, Context, Element, Entity, Styled, TextAlign, TextRun, Window, canvas, font, px};
use zbook_core::anchor::{parse_link, scan_note};
use zorite_editor::EditorState;

impl NoteView {
    pub(super) fn quote(&mut self, block: &str, at: QuoteAt, cx: &mut Context<Self>) -> bool {
        match self.load {
            Load::Loading => {
                self.quotes.push((block.to_owned(), at));
                return true;
            }
            Load::Failed(_) => return false,
            Load::Ready if self.compare.is_some() || self.state == SaveState::Deleted => {
                return false;
            }
            Load::Ready => {}
        }
        let at_caret = at == QuoteAt::Caret;
        let caret = self.caret;
        let near = (at_caret && self.placed).then_some(caret);
        self.editor.update(cx, |editor, cx| {
            editor.finish_composing(cx);
            let new = edits::insert_block(editor.text(), near, block);
            editor.replace_range(new.at..new.at, &new.text, cx);
            editor.set_cursor(if at_caret { new.caret } else { caret }, cx);
        });
        true
    }

    pub(super) fn open_link(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        if url.starts_with("http://") || url.starts_with("https://") {
            return cx.open_url(url);
        }
        if !url.starts_with("zbook:") {
            return;
        }
        let Some(link) = parse_link(url) else {
            let why = ShowError(s::BAD_LINK.into());
            return self.models.dispatch(why, window, cx);
        };
        let quotes = scan_note(self.editor.read(cx).text());
        let quote = quotes.into_iter().find(|l| l.target == link);
        let open = OpenQuoteSource {
            from: self.tab.id,
            link,
            quote: quote.map(|l| l.quote).unwrap_or_default(),
        };
        self.models.dispatch(open, window, cx);
    }
}

/// Chữ mờ ở dòng trống dưới một trích dẫn. Vẽ sau trình soạn trong cùng khung hình nên biết con trỏ đang ở đâu;
/// không nằm trong file.
pub(super) fn invitation(
    editor: Entity<EditorState>,
    step: TextStep,
    family: &'static str,
) -> impl Element {
    let paint = move |_, (), window: &mut Window, cx: &mut App| {
        let state = editor.read(cx);
        if state.is_composing() || !edits::wants_own_words(state.text(), state.cursor()) {
            return;
        }
        let Some(caret) = state.caret_screen_bounds() else {
            return;
        };
        let run = TextRun {
            len: s::QUOTE_OWN_WORDS.len(),
            font: font(family),
            color: theme(cx).text_tertiary,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = (window.text_system()).shape_line(
            s::QUOTE_OWN_WORDS.into(),
            px(step.size),
            &[run],
            None,
        );
        let height = caret.size.height;
        let painted = line.paint(caret.origin, height, TextAlign::Left, None, window, cx);
        if let Err(error) = painted {
            eprintln!("zbook: không vẽ được chữ mờ: {error}");
        }
    };
    canvas(|_, _, _| (), paint).absolute().size_full()
}
