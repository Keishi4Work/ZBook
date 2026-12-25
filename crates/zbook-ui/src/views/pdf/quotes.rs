//! Dấu ở lề trái tại những chỗ đã trích vào ghi chú (NOTE-06).

use super::select::selected_text;
use super::source::QuoteMark;
use super::{PdfView, Selection, line_rects};
use crate::actions::OpenNoteQuote;
use crate::model::library::Library;
use crate::service::{ItemId, PaperTheme};
use crate::strings as s;
use crate::theme::tokens::{Colors, radius, size, space};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{MenuItem, Tip, icon};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, Task, Window, accesskit::Role, div, point, px,
};
use gpui_kit::TestSupportExt;
use zbook_core::PageIx;

#[derive(Default)]
pub(super) struct Quotes {
    list: Vec<QuoteMark>,
    /// [`Library::notes_version`] lúc đọc `list`.
    version: u64,
    loading: Option<Task<()>>,
}

impl Quotes {
    pub fn outdated(&self, library: &Library) -> bool {
        self.version != library.notes_version
    }
}

/// Một dấu: góc trên trái tính từ góc pane, và các trích dẫn nằm ở đó.
pub(super) struct QuoteSpot {
    pub left: f32,
    pub top: f32,
    marks: Vec<usize>,
}

impl PdfView {
    /// Đọc lại từ kho: lúc mở, khi ghi chú vừa lưu, và khi chữ của trang vừa được nhận dạng lại.
    pub(super) fn load_quotes(&mut self, cx: &mut Context<Self>) {
        self.quotes.version = self.models.library.read(cx).notes_version;
        let marks = self.source.quotes(self.doc, cx);
        self.quotes.loading = Some(cx.spawn(async move |this, cx| {
            let marks = marks.await;
            this.update(cx, |this, cx| match marks {
                Ok(marks) => {
                    this.quotes.list = marks;
                    cx.notify();
                }
                Err(error) => eprintln!("zbook: không đọc được các đoạn đã trích: {error:#}"),
            })
            .ok();
        }));
    }

    /// Các dấu đang nhìn thấy. Dấu sát nhau quá thì gộp, để không đè lên nhau khi thu nhỏ trang.
    pub(super) fn quote_spots(&self, cx: &Context<Self>) -> Vec<QuoteSpot> {
        let library = self.models.library.read(cx);
        let mut spots: Vec<QuoteSpot> = Vec::new();
        for (at, mark) in self.quotes.list.iter().enumerate() {
            if !library.has(ItemId::Note(mark.note)) {
                continue;
            }
            let Some((left, middle)) = self.beside(mark.into()) else {
                continue;
            };
            let top = middle - size::HIT_MIN / 2.0;
            let near = |s: &&mut QuoteSpot| {
                (s.top - top).abs() < size::HIT_MIN && (s.left - left).abs() < size::HIT_MIN
            };
            match spots.iter_mut().find(near) {
                Some(spot) => spot.marks.push(at),
                None => spots.push(QuoteSpot {
                    left,
                    top,
                    marks: vec![at],
                }),
            }
        }
        spots
    }

    /// Chỗ đặt dấu ở lề cho một đoạn: mép trái, và giữa dòng đầu theo chiều dọc, tính từ góc pane. Nằm bên trái
    /// cột chữ và mọi chữ ngang hàng, nên không đè lên cột bên cạnh. `None` khi dòng đó ngoài vùng nhìn.
    pub(super) fn beside(&self, selection: Selection) -> Option<(f32, f32)> {
        let (start, end) = selection.ordered();
        let sees = |page| self.page_bounds(page).filter(|b| b.intersects(&self.view));
        let mut page = start.page;
        // Đoạn có thể bắt đầu ngay chỗ xuống dòng cuối trang: chữ đầu tiên nằm ở trang sau
        let (whole, text, own) = loop {
            let (seen, next) = (sees(page), PageIx(page.0 + 1));
            if seen.is_none() && (page == end.page || sees(next).is_none()) {
                return None;
            }
            let text = self.chars(page)?;
            let range = selection.on_page(page, text.chars.len() as u32);
            let own = range.map_or_else(Vec::new, |range| line_rects(text, range));
            if !own.is_empty() {
                break (seen?, text, own);
            }
            if page == end.page {
                return None;
            }
            page = next;
        };
        let first = own.first()?;
        let len = text.chars.len() as u32;
        let y = |v: f32| f32::from(whole.origin.y - self.view.origin.y + whole.size.height * v);
        let middle = y((first[1] + first[3]) / 2.0);
        if middle < -size::HIT_MIN || middle > self.height() as f32 + size::HIT_MIN {
            return None;
        }
        let left = margin(&own, &line_rects(text, 0..len));
        let left = f32::from(whole.origin.x - self.view.origin.x + whole.size.width * left);
        Some(((left - metrics::DOT_GAP).max(space::S4), middle))
    }

    pub(super) fn quote_layer(
        &self,
        spots: Vec<QuoteSpot>,
        stops: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        // Dấu nằm trên giấy, nên theo màu giấy chứ không theo màu app
        let paper = self.models.prefs.read(cx).paper(theme(cx).dark);
        let colors = match paper {
            PaperTheme::Dark => Colors::dark(),
            PaperTheme::Original | PaperTheme::Soft => Colors::light(),
        };
        let ring = theme(cx).focus_ring();
        let draw = |(id, spot): (usize, QuoteSpot)| {
            let QuoteSpot { left, top, marks } = spot;
            let label = self.quoted_in(&marks, cx);
            let (hover, line, ring) = (colors.bg_hover, colors.accent, ring.clone());
            div()
                .id(("quote-mark", id))
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .tab_index(0)
                .tab_stop(stops)
                .absolute()
                .left(px(left))
                .top(px(top))
                .size(px(size::HIT_MIN))
                .h_row()
                .justify_center()
                .rounded(px(radius::ROW))
                .border_2()
                .hover(move |d| d.bg(hover).border_color(line))
                .focus_visible(move |d| d.shadow(ring))
                .child(icon(IconName::Quote, metrics::ICON_SM, colors.kind_note))
                .tooltip(Tip::build(label, None))
                .block_mouse_except_scroll()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_quotes(&marks, (left, top), window, cx)
                }))
                .into_any_element()
        };
        spots.into_iter().enumerate().map(draw).collect()
    }

    /// Lời của dấu: tên ghi chú, hoặc số chỗ trích.
    fn quoted_in(&self, marks: &[usize], cx: &Context<Self>) -> gpui::SharedString {
        let note = |at: &usize| self.quotes.list[*at].note;
        let mut titles = marks.iter().map(note);
        let first = titles.next();
        let title = first.and_then(|n| self.models.library.read(cx).title(ItemId::Note(n)));
        match title {
            Some(title) if titles.all(|n| Some(n) == first) => s::quoted_into(&title).into(),
            _ => s::quoted_times(marks.len()).into(),
        }
    }

    /// Một chỗ thì tới luôn, nhiều chỗ thì hỏi.
    fn open_quotes(
        &self,
        marks: &[usize],
        (left, top): (f32, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let marks: Vec<_> = marks
            .iter()
            .filter_map(|at| self.quotes.list.get(*at))
            .collect();
        let open = |mark: &QuoteMark| OpenNoteQuote {
            from: self.tab.id,
            note: mark.note,
            quote: mark.quote,
        };
        if let [one] = marks[..] {
            return self.models.dispatch(open(one), window, cx);
        }
        let library = self.models.library.read(cx);
        let entries = marks.iter().filter_map(|mark| {
            let title = library.title(ItemId::Note(mark.note))?;
            let item = MenuItem::new(IconName::NotebookPen, title, open(mark));
            // Cùng một ghi chú thì phân biệt bằng chữ đã trích
            let same = marks.iter().filter(|m| m.note == mark.note).count() > 1;
            let words = || self.first_words((*mark).into(), metrics::QUOTE_HEAD);
            Some(if same {
                item.meta(words()).into()
            } else {
                item.into()
            })
        });
        let entries = entries.collect();
        let at = self.view.origin + point(px(left), px(top + size::HIT_MIN + space::S4));
        (self.models.menus).update(cx, |menus, cx| menus.open(entries, at, cx));
    }

    /// Mấy chữ đầu của một đoạn, gọn thành một dòng.
    pub(super) fn first_words(&self, selection: Selection, most: usize) -> String {
        let text = selected_text(selection, |page| self.chars(page));
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        match words.char_indices().nth(most) {
            Some((cut, _)) => format!("{}…", words[..cut].trim_end()),
            None => words,
        }
    }
}

impl From<&QuoteMark> for Selection {
    fn from(mark: &QuoteMark) -> Self {
        let (anchor, head) = (mark.start, mark.end);
        Self { anchor, head }
    }
}

/// Mép trái của cột chữ chứa đoạn, hoặc của chữ ngang hàng với dòng đầu nếu còn ở bên trái hơn.
fn margin(own: &[[f32; 4]], page: &[[f32; 4]]) -> f32 {
    let first = own[0];
    let from = own.iter().map(|r| r[0]).fold(first[0], f32::min);
    let to = own.iter().map(|r| r[2]).fold(first[2], f32::max);
    let beside = |r: &&[f32; 4]| r[1] < first[3] && r[3] > first[1];
    let column = |r: &&[f32; 4]| r[0] < to && r[2] > from;
    let near = page.iter().filter(|r| beside(r) || column(r));
    near.map(|r| r[0]).fold(from, f32::min)
}

#[cfg(test)]
mod tests {
    use super::margin;

    #[test]
    fn marks_stay_left_of_everything_on_their_line() {
        let line = |left: f32, top: f32| [left, top, left + 0.3, top + 0.02];
        // Hai cột, cột trái ngắn hơn
        let page = [
            line(0.1, 0.1),
            line(0.1, 0.2),
            line(0.55, 0.1),
            line(0.55, 0.5),
        ];
        assert_eq!(margin(&[line(0.55, 0.1)], &page), 0.1);
        assert_eq!(margin(&[line(0.55, 0.5)], &page), 0.55);
        // Đoạn bắt đầu giữa dòng, hoặc ở dòng thụt vào
        assert_eq!(margin(&[[0.3, 0.2, 0.4, 0.22]], &page), 0.1);
        assert_eq!(margin(&[line(0.13, 0.3)], &page), 0.1);
    }
}
