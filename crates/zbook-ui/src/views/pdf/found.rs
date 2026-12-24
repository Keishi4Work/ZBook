//! Nối [`PdfView`] với tìm kiếm và tiến độ đọc: nhảy tới chỗ khớp, tô, báo trang đang nhìn thấy
//! (docs/ui/search.md mục 5, 07 mục 7.4).

use super::flash::Flash;
use super::source::PageText;
use super::{Jump, PageChars, PdfView, Selection, ViewAnchor, selected_text};
use crate::model::reading::SeenPage;
use crate::model::search::{HitPos, Reveal, SearchEvent};
use crate::service::{DocStatus, ItemId, PaperTheme};
use crate::theme::{Theme, metrics, tokens};
use gpui::{Bounds, Context, Hsla, Pixels, Task, px};
use std::collections::HashMap;
use std::ops::Range;
use zbook_core::PageIx;
use zbook_core::anchor::TextPos;

/// Chỗ khớp đang tô ở một tab.
pub(super) struct Found {
    reveal: Reveal,
    /// Chỗ khớp của những trang đã nạp chữ, theo ký tự.
    pages: HashMap<PageIx, Vec<Range<u32>>>,
    /// Trang có chỗ khớp trong cả file, tăng dần, cho các vạch cạnh thanh cuộn.
    spread: Vec<PageIx>,
    finding: Option<Task<()>>,
}

impl Found {
    /// Trang có chỗ khớp, và trang của chỗ hiện tại.
    pub(super) fn spread(&self) -> (&[PageIx], Option<PageIx>) {
        (&self.spread, self.reveal.page)
    }
}

impl PdfView {
    pub(super) fn search_event(&mut self, event: SearchEvent, cx: &mut Context<Self>) {
        match event {
            SearchEvent::Restore(tab) if tab == self.tab.id => {
                if let Some(before) = self.before.take() {
                    self.jump_to(before, cx);
                }
            }
            SearchEvent::Commit(tab) if tab == self.tab.id => self.before = None,
            _ => {}
        }
    }

    /// Làm theo yêu cầu nhảy mới nhất của tab, và bỏ dấu tô khi bảng tìm đóng.
    pub(super) fn follow_search(&mut self, cx: &mut Context<Self>) {
        let search = self.models.search.read(cx);
        let previewing = search.previewing(self.tab.id);
        let Some(reveal) = search.reveal_in(self.tab.id).cloned() else {
            if self.found.take().is_some() {
                cx.notify();
            }
            return;
        };
        if reveal.seq <= self.followed {
            return;
        }
        self.followed = reveal.seq;
        if let Some(page) = reveal.page {
            // Chỉ lượt xem trước mới có chỗ để trả về; nhảy hẳn thì đây là chỗ mới.
            if previewing {
                let here = self.jump.unwrap_or(Jump::Center(self.center));
                self.before.get_or_insert(here);
            } else {
                self.before = None;
            }
            let jump = if let Some((start, _)) = reveal.passage {
                Jump::Char(start, metrics::PASSAGE_AT)
            } else if reveal.query.is_empty() {
                Jump::Top(ViewAnchor {
                    page,
                    y_frac: reveal.y.unwrap_or(0.0).into(),
                })
            } else {
                let at = TextPos {
                    page,
                    ch: reveal.at,
                };
                Jump::Char(at, metrics::FOUND_AT)
            };
            self.jump_to(jump, cx);
        }
        self.flash = reveal.passage.map(Flash::new);
        self.look_up(reveal, cx);
        cx.notify();
    }

    fn look_up(&mut self, reveal: Reveal, cx: &mut Context<Self>) {
        if reveal.query.is_empty() {
            self.found = None;
            return;
        }
        let old = self.found.take().filter(|f| f.reveal.query == reveal.query);
        // Cùng từ khóa và file đã đọc hết chữ thì các vạch không đổi.
        let done = old.is_some() && self.status == DocStatus::Ready;
        let (spread, finding) = old.map_or_else(Default::default, |f| (f.spread, f.finding));
        self.found = Some(Found {
            reveal,
            pages: HashMap::new(),
            spread,
            finding,
        });
        if !done {
            self.find_pages(cx);
        }
    }

    /// Tìm lại các trang có chỗ khớp trong cả file. Trong lúc chờ vẫn hiện các vạch cũ.
    pub(super) fn find_pages(&mut self, cx: &mut Context<Self>) {
        let Some(found) = &mut self.found else { return };
        let (item, query) = (ItemId::Pdf(self.doc), found.reveal.query.clone());
        let hits = self.models.service.find_in_file(item, query, cx);
        found.finding = Some(cx.spawn(async move |this, cx| {
            // Hỏng thì chỉ thiếu các vạch: chỗ khớp trên trang vẫn tô.
            let Ok(hits) = hits.await else { return };
            this.update(cx, |this, cx| {
                if let Some(found) = &mut this.found {
                    found.spread = pages_of(&hits);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Tìm chỗ khớp trên một trang sắp vẽ, một lần cho mỗi trang.
    pub(super) fn find_on(&mut self, page: PageIx) {
        let Some(found) = &mut self.found else { return };
        let Some(text) = self.texts.get(&page).and_then(PageChars::ready) else {
            return;
        };
        found.pages.entry(page).or_insert_with(|| {
            let text: String = text.chars.iter().collect();
            let here = page_hit(&found.reveal, page);
            (found.reveal.query.find_in(&text).into_iter())
                // Trang chỉ có vài từ rời thì không phải kết quả, trừ trang đang được chỉ tới.
                .filter(|hit| hit.phrase || here.is_some())
                .map(|hit| hit.range)
                .collect()
        });
    }

    pub(super) fn forget_found(&mut self, page: PageIx) {
        if let Some(found) = &mut self.found {
            found.pages.remove(&page);
        }
    }

    /// Nền của các chỗ khớp trên một trang. Viền của chỗ hiện tại là một khung lớn hơn nằm dưới.
    pub(super) fn match_marks(
        &self,
        page: PageIx,
        rects: impl Fn(Selection) -> Vec<Bounds<Pixels>>,
        paper: PaperTheme,
        t: &Theme,
    ) -> Vec<(Bounds<Pixels>, Hsla)> {
        let Some(found) = &self.found else {
            return Vec::new();
        };
        let current = page_hit(&found.reveal, page);
        let dark = matches!(paper, PaperTheme::Dark);
        let (mut under, mut over) = (Vec::new(), Vec::new());
        for range in found.pages.get(&page).into_iter().flatten() {
            let span = |ch| TextPos { page, ch };
            let rects = rects(Selection {
                anchor: span(range.start),
                head: span(range.end),
            });
            // Trang tối có chữ sáng: nền vàng đậm sẽ nuốt chữ, nên chỉ đổi viền.
            let (bg, line) = match (dark, current == Some(range.start)) {
                (true, true) => (tokens::paper::dark_match_bg(), Some(t.match_current)),
                (true, false) => (tokens::paper::dark_match_bg(), None),
                (false, true) => (t.match_current, Some(t.match_current_line)),
                (false, false) => (t.match_bg, None),
            };
            for rect in rects {
                under.extend(line.map(|line| (rect.dilate(px(1.0)), line)));
                over.push((rect, bg));
            }
        }
        under.extend(over);
        under
    }

    /// Chữ `at` chưa nhìn thấy thì đưa nó xuống `share` chiều cao vùng nhìn. Chưa nạp chữ thì tới đầu trang trước.
    pub(super) fn show_char(&mut self, at: TextPos, share: f64) {
        let top = Jump::Top(ViewAnchor {
            page: at.page,
            y_frac: 0.0,
        });
        let Some(text) = self.texts.get(&at.page).and_then(PageChars::ready) else {
            self.jump = Some(top);
            self.settle_jump();
            self.seeking = Some((at, share));
            return;
        };
        let Some((row, height)) = self.pages.row(at.page) else {
            return;
        };
        // Trang vừa được nhận dạng lại có thể ngắn hơn lúc tìm.
        let Some(b) = text.boxes.get(at.ch as usize) else {
            self.jump = Some(top);
            return self.settle_jump();
        };
        let unit = |v: u16| row + height * f64::from(v) / 65535.0;
        let line = [unit(b[1]), unit(b[3])];
        let view = self.pages.offset(self.center) - self.height() / 2.0;
        if line[0] >= view && line[1] <= view + self.height() {
            return;
        }
        // Trang thấp hơn vùng nhìn thì thấy trọn trang, và số trang ở thanh dưới là đúng trang này.
        if height + f64::from(metrics::PAPER_GAP) <= self.height() {
            self.jump = Some(top);
            return self.settle_jump();
        }
        let center = (line[0] + line[1]) / 2.0 + self.height() * (0.5 - share);
        self.center = self.pages.anchor(center);
    }

    /// Người dùng tự cuộn, lật trang hoặc bấm vào trang: ở lại đây, không về chỗ trước lúc xem trước.
    pub(super) fn stay(&mut self, cx: &mut Context<Self>) {
        self.seeking = None;
        // Chưa kịp sáng mà người dùng đã đi chỗ khác
        self.flash.take_if(|f| f.since.is_none());
        let (search, tab) = (self.models.search.clone(), self.tab.id);
        if search.read(cx).previewing(tab) {
            // Có thể đang giữa lúc dựng khung hình.
            cx.defer(move |cx| search.update(cx, |search, cx| search.commit(tab, cx)));
        }
    }

    /// Báo các trang đang nhìn thấy, nếu khác lần trước.
    pub(super) fn report_seen(&self, visible: Range<u32>, top: f64, cx: &mut Context<Self>) {
        let height = self.height();
        if height <= 0.0 {
            return;
        }
        let seen: Vec<_> = visible
            .map(PageIx)
            .filter_map(|page| {
                let (row, tall) = self.pages.row(page)?;
                let tall = tall.max(1.0);
                let shown = (row + tall).min(top + height) - row.max(top);
                // Hở chưa tới một pixel là sai số làm tròn.
                (shown >= 1.0).then(|| SeenPage {
                    page,
                    page_frac: (shown / tall) as f32,
                    viewport_frac: (shown / height) as f32,
                    top: ((top - row) / tall) as f32,
                    word_count: self.words.get(&page).copied(),
                })
            })
            .collect();
        let (reading, tab) = (self.models.reading.clone(), self.tab);
        if reading.read(cx).seen(tab.id) != seen {
            cx.defer(move |cx| reading.update(cx, |reading, cx| reading.report(tab, seen, cx)));
        }
    }

    /// Báo chữ đang chọn, để `Ctrl+Shift+F` điền sẵn.
    pub(super) fn report_selection(&mut self, cx: &mut Context<Self>) {
        if self.selecting || self.selection == self.told {
            return;
        }
        self.told = self.selection;
        let chars = |page| self.texts.get(&page).and_then(PageChars::ready);
        let text = self.selection.filter(|s| !s.is_empty());
        let text = text.map(|s| selected_text(s, chars).into());
        let (search, tab) = (self.models.search.clone(), self.tab.id);
        cx.defer(move |cx| search.update(cx, |search, _| search.select(tab, text)));
    }
}

/// Vị trí chỗ khớp hiện tại, nếu nó ở trang này.
fn page_hit(reveal: &Reveal, page: PageIx) -> Option<u32> {
    (reveal.page == Some(page)).then_some(reveal.at)
}

fn pages_of(hits: &[HitPos]) -> Vec<PageIx> {
    let mut pages: Vec<_> = hits.iter().filter_map(|h| h.page).collect();
    pages.sort_unstable();
    pages.dedup();
    pages
}

pub(super) fn words(text: &PageText) -> u32 {
    let word = |c: &char| !c.is_whitespace();
    text.chars
        .chunk_by(|a, b| word(a) == word(b))
        .filter(|run| word(&run[0]))
        .count() as u32
}

/// Các vạch cạnh thanh cuộn, theo phần chiều cao pane. Vạch cách nhau dưới `near` thì gộp.
pub(super) fn ticks(pages: &[PageIx], total: u32, near: f32) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    for page in pages {
        let at = page.0 as f32 / total.max(1) as f32;
        if out.last().is_none_or(|last| at - last >= near) {
            out.push(at);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_words_like_a_reader() {
        let text = |s: &str| PageText {
            chars: s.chars().collect(),
            boxes: Vec::new(),
        };
        assert_eq!(words(&text("  kỳ vọng\ncó điều kiện ")), 5);
        assert_eq!(words(&text("")), 0);
    }

    #[test]
    fn close_ticks_become_one() {
        let pages: Vec<_> = [0, 1, 2, 50, 99].map(PageIx).into();
        assert_eq!(ticks(&pages, 100, 0.025), [0.0, 0.5, 0.99]);
        assert_eq!(ticks(&[], 0, 0.1), [] as [f32; 0]);
    }
}
