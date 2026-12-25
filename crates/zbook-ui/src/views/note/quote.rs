//! Đoạn trích PDF trong ghi chú: chèn vào, mời viết lại, và bấm liên kết để về nguồn (NOTE-04, NOTE-05).

use super::{Load, NoteView, SaveState, edits};
use crate::actions::{OpenQuoteSource, ShowError};
use crate::strings as s;
use crate::theme::{TextStep, theme};
use crate::views::placeholder::QuoteAt;
use gpui::{
    App, Context, Element, Entity, Focusable, Styled, TextAlign, TextRun, Window, canvas, font, px,
};
use zbook_core::anchor::{parse_link, scan_note};
use zorite_editor::EditorState;

/// Đoạn trích đang chờ.
pub(super) struct Waiting {
    block: String,
    at: QuoteAt,
    /// Khe nằm ngay dưới hoặc xa hơn từ đang ghép: tính từ cuối ghi chú, vì từ đó còn dài ra hay ngắn lại.
    tail: Option<usize>,
}

impl NoteView {
    /// `false`: ghi chú không nhận được.
    pub(super) fn quote(
        &mut self,
        block: &str,
        at: QuoteAt,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.refuses_quotes() {
            return false;
        }
        if !self.puts_off(block, at, cx) {
            let typing = self.editor.focus_handle(cx).is_focused(window);
            self.insert_quote(block, at, typing, cx);
        }
        true
    }

    /// `true`: chưa chèn được, để dành.
    fn puts_off(&mut self, block: &str, at: QuoteAt, cx: &Context<Self>) -> bool {
        let loading = matches!(self.load, Load::Loading);
        // Đang ghép dấu thì bộ gõ còn gửi lại cả từ: chèn lúc này là nhân đôi từ đó
        let wait = loading || self.editor.read(cx).is_composing();
        if wait {
            let editor = self.editor.read(cx);
            let tail = match at {
                QuoteAt::Gap(gap) if !loading && gap >= editor.cursor() => {
                    Some(editor.text().len().saturating_sub(gap))
                }
                _ => None,
            };
            let block = block.to_owned();
            self.quotes.push(Waiting { block, at, tail });
            self.held = loading.then(|| cx.entity());
        }
        wait
    }

    /// Dán lời của AI: thành khối riêng dưới khối có con trỏ, không chen vào giữa câu của người học.
    pub(super) fn paste_block(&mut self, block: &str, cx: &mut Context<Self>) {
        if self.refuses_quotes() {
            return self.say_refused(cx);
        }
        self.placed = true;
        if !self.puts_off(block, QuoteAt::Caret, cx) {
            self.insert_quote(block, QuoteAt::Caret, false, cx);
        }
    }

    fn refuses_quotes(&self) -> bool {
        matches!(self.load, Load::Failed(_))
            || self.compare.is_some()
            || matches!(self.state, SaveState::Conflict | SaveState::Deleted)
    }

    /// `typing`: bàn phím đang ở ghi chú này. Trả về chỗ đã chèn và số byte.
    fn insert_quote(
        &mut self,
        block: &str,
        at: QuoteAt,
        typing: bool,
        cx: &mut App,
    ) -> (usize, usize) {
        let here = at != QuoteAt::End;
        let placed = self.placed;
        self.editor.update(cx, |editor, cx| {
            let caret = editor.cursor();
            let text = editor.text();
            let new = match at {
                QuoteAt::Gap(0) => edits::insert_at(text, 0, block),
                // Chữ có thể đã đổi từ lúc thả: vẫn phải là cuối một khối
                QuoteAt::Gap(gap) => {
                    edits::insert_block(text, Some(text.floor_char_boundary(gap)), block)
                }
                QuoteAt::Caret if placed => edits::insert_block(text, Some(caret), block),
                QuoteAt::Caret | QuoteAt::End => edits::insert_block(text, None, block),
            };
            // Đang viết dở một dòng thì con trỏ ở yên, để chữ gõ tiếp không rơi xuống dưới đoạn trích
            let stays = (!here || typing) && !edits::on_blank_line(text, caret);
            let caret = if stays || !here && caret != new.at {
                edits::follow(caret, &(new.at..new.at), new.text.len())
            } else {
                new.caret
            };
            editor.replace_range(new.at..new.at, &new.text, cx);
            editor.set_cursor(caret, cx);
            (new.at, new.text.len())
        })
    }

    /// Chèn những đoạn trích đã chờ.
    pub(super) fn insert_waiting(&mut self, typing: bool, cx: &mut App) {
        let waiting = std::mem::take(&mut self.quotes);
        if self.refuses_quotes() && !waiting.is_empty() {
            return self.say_refused(cx);
        }
        let len = self.editor.read(cx).text().len();
        // Chèn một lần cho cả nhóm cùng chỗ, nếu không đoạn tới sau sẽ nằm trên đoạn tới trước
        let mut groups: Vec<(QuoteAt, String)> = Vec::new();
        for Waiting { block, at, tail } in waiting {
            let at = tail.map_or(at, |tail| QuoteAt::Gap(len.saturating_sub(tail)));
            match groups.iter_mut().find(|group| group.0 == at) {
                Some((_, blocks)) => {
                    blocks.push_str("\n\n");
                    blocks.push_str(&block);
                }
                None => groups.push((at, block)),
            }
        }
        // Chỗ con trỏ đi trước, vì thả vào khe có thể dời con trỏ
        groups.sort_by_key(|(at, _)| *at != QuoteAt::Caret);
        // Mỗi lần chèn đẩy các khe bên dưới xuống
        let mut before: Vec<(usize, usize)> = Vec::new();
        for (at, blocks) in groups {
            let at = match at {
                QuoteAt::Gap(gap) => QuoteAt::Gap(before.iter().fold(gap, |gap, (at, len)| {
                    gap + if *at <= gap { *len } else { 0 }
                })),
                other => other,
            };
            before.push(self.insert_quote(&blocks, at, typing, cx));
        }
    }

    /// Đóng tab giữa lúc ghép dấu: bộ gõ sẽ không báo gì nữa, nên chèn luôn những đoạn còn chờ.
    pub(super) fn insert_last(&mut self, cx: &mut App) {
        if self.quotes.is_empty() {
            return;
        }
        self.insert_waiting(false, cx);
        if let Some(buffer) = &mut self.buffer {
            buffer.edit(self.editor.read(cx).text().into());
        }
    }

    pub(super) fn say_refused(&self, cx: &mut App) {
        let (models, window) = (self.models.clone(), self.window);
        cx.defer(move |cx| {
            let why = ShowError(s::QUOTE_REFUSED.into());
            // Cửa sổ đã đóng thì không còn chỗ để báo
            (window.update(cx, |_, window, cx| models.dispatch(why, window, cx))).ok();
        });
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
