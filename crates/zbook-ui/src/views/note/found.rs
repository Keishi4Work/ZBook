//! Nối [`NoteView`] với tìm kiếm: nhảy tới chỗ khớp, tô, trả lại chỗ cũ (docs/ui/search.md mục 5).

use super::NoteView;
use crate::model::search::{Reveal, SearchEvent};
use gpui::{Context, Pixels};
use std::ops::Range;

/// Chỗ khớp đang tô.
pub(super) struct Found {
    reveal: Reveal,
}

impl NoteView {
    pub(super) fn search_event(&mut self, event: SearchEvent, cx: &mut Context<Self>) {
        match event {
            SearchEvent::Restore(tab) if tab == self.tab.id => {
                if let Some(y) = self.before.take() {
                    self.seek = None;
                    self.scroll_to(y, cx);
                }
            }
            SearchEvent::Commit(tab) if tab == self.tab.id => self.before = None,
            _ => {}
        }
    }

    /// Làm theo yêu cầu nhảy mới nhất của tab, và bỏ dấu tô khi bảng tìm đóng.
    pub(super) fn follow_search(&mut self, cx: &mut Context<Self>) {
        if self.buffer.is_none() {
            return;
        }
        let search = self.models.search.read(cx);
        let previewing = search.previewing(self.tab.id);
        let Some(reveal) = search.reveal_in(self.tab.id).cloned() else {
            if self.found.take().is_some() {
                (self.editor).update(cx, |editor, cx| editor.set_search(Vec::new(), None, cx));
            }
            return;
        };
        if reveal.seq <= self.followed {
            return;
        }
        self.followed = reveal.seq;
        if previewing {
            self.before.get_or_insert(self.scroll.offset().y);
        } else {
            self.before = None;
        }
        let quote = reveal.quote;
        self.found = Some(Found { reveal });
        self.seek = self.find_again(cx);
        self.flash = None;
        if let Some(quote) = quote {
            self.flash_quote(quote, cx);
        }
        cx.notify();
    }

    /// Tô lại các chỗ khớp theo chữ đang có; trả về chỗ đang xem, theo byte.
    pub(super) fn find_again(&mut self, cx: &mut Context<Self>) -> Option<usize> {
        let reveal = &self.found.as_ref()?.reveal;
        let text = self.editor.read(cx).text();
        let hits: Vec<Range<u32>> = (reveal.query.find_in(text).into_iter())
            .map(|hit| hit.range)
            .collect();
        // Ghi chú có thể đã sửa từ lúc tìm: chỗ khớp gần nhất
        let far = |h: &Range<u32>| h.start.abs_diff(reveal.at);
        let current = (0..hits.len()).min_by_key(|i| far(&hits[*i]));
        let marks = byte_ranges(text, &hits);
        let at = current.map(|i| marks[i].start);
        self.editor
            .update(cx, |editor, cx| editor.set_search(marks, current, cx));
        at
    }

    pub(super) fn report_selection(&mut self, cx: &mut Context<Self>) {
        let editor = self.editor.read(cx);
        let range = editor.selection();
        let chosen = (!range.is_empty()).then(|| editor.text()[range].to_owned().into());
        let tab = self.tab.id;
        self.models
            .search
            .update(cx, |search, _| search.select(tab, chosen));
    }

    fn scroll_to(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let by = y - self.scroll.offset().y;
        self.scroll_by(by, cx);
    }
}

/// Đổi các khoảng ký tự, đã xếp theo thứ tự, sang khoảng byte.
fn byte_ranges(text: &str, chars: &[Range<u32>]) -> Vec<Range<usize>> {
    let mut starts = text
        .char_indices()
        .map(|(at, _)| at)
        .chain([text.len()])
        .enumerate();
    let mut seen = (0, 0);
    let mut byte = |ch: u32| {
        while seen.0 < ch as usize {
            match starts.next() {
                Some(next) => seen = next,
                None => break,
            }
        }
        if ch == 0 { 0 } else { seen.1 }
    };
    chars.iter().map(|r| byte(r.start)..byte(r.end)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_ranges_become_byte_ranges() {
        let text = "ế ab đ";
        assert_eq!(byte_ranges(text, &[0..1, 2..4, 5..6]), [0..3, 4..6, 7..9]);
        assert_eq!(byte_ranges(text, &[0..0, 1..1]), [0..0, 3..3]);
        assert_eq!(byte_ranges("", &[0..0]), [0..0]);
    }
}
