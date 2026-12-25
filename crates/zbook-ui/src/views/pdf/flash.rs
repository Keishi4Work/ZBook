//! Đoạn vừa tới từ một trích dẫn: viền màu nhấn giữ một lúc rồi mờ dần (docs/ui/note.md, "Đi lại giữa ghi chú và nguồn").

use super::{PageChars, PdfView, Selection, paper_bg};
use crate::service::PaperTheme;
use crate::theme::{Theme, metrics};
use crate::ui::Glow;
use gpui::{Bounds, Context, Hsla, Pixels, Window, px};
use zbook_core::anchor::TextPos;

pub(super) struct Flash {
    selection: Selection,
    pub glow: Glow,
    /// Từ 1 xuống 0.
    strength: f32,
}

impl Flash {
    pub fn new((anchor, head): (TextPos, TextPos)) -> Self {
        Self {
            selection: Selection { anchor, head },
            glow: Glow::default(),
            strength: 1.0,
        }
    }
}

/// Kéo mỗi dòng xuống chạm dòng dưới, để cả đoạn chung một viền. Khe lớn hơn một dòng là hai cột hay hai khối.
fn joined(mut lines: Vec<Bounds<Pixels>>) -> Vec<Bounds<Pixels>> {
    for i in 1..lines.len() {
        let next = lines[i].top();
        let line = &mut lines[i - 1];
        let gap = next - line.bottom();
        if gap > px(0.0) && gap < line.size.height {
            line.size.height += gap;
        }
    }
    lines
}

impl PdfView {
    /// Gọi một lần mỗi khung hình, sau khi đã cuộn tới nơi.
    pub(super) fn advance_flash(&mut self, window: &Window, cx: &Context<Self>) {
        let Some(flash) = &mut self.flash else { return };
        let page = flash.selection.ordered().0.page;
        // Trang chưa có chữ thì chưa vẽ được
        if !flash.glow.started() && self.texts.get(&page).and_then(PageChars::ready).is_none() {
            return;
        }
        let now = cx.background_executor().now();
        flash.glow.start(now);
        match flash.glow.strength(now, cx.reduce_motion()) {
            Some(strength) => {
                flash.strength = strength;
                Self::again(window, cx);
            }
            None => self.flash = None,
        }
    }

    pub(super) fn flash_marks(
        &self,
        rects: impl Fn(Selection) -> Vec<Bounds<Pixels>>,
        paper: PaperTheme,
        t: &Theme,
    ) -> Vec<(Bounds<Pixels>, Hsla)> {
        let Some(flash) = self.flash.as_ref().filter(|f| f.glow.started()) else {
            return Vec::new();
        };
        let lines = joined(rects(flash.selection));
        let line = t.accent.opacity(flash.strength);
        let tint = t.accent.opacity(metrics::FLASH_TINT * flash.strength);
        let inside = paper_bg(paper).blend(tint);
        let outline = lines
            .iter()
            .map(|b| (b.dilate(px(metrics::FLASH_LINE)), line));
        outline.chain(lines.iter().map(|b| (*b, inside))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn lines_of_a_passage_share_one_outline() {
        let line = |top: f32| Bounds::new(point(px(0.0), px(top)), size(px(100.0), px(10.0)));
        let bottoms = |lines: Vec<Bounds<Pixels>>| {
            let all = joined(lines).into_iter();
            all.map(|b| f32::from(b.bottom())).collect::<Vec<_>>()
        };
        assert_eq!(bottoms(vec![line(0.0), line(14.0)]), [14.0, 24.0]);
        // Đoạn sang cột bên, hay cách xa
        assert_eq!(bottoms(vec![line(300.0), line(0.0)]), [310.0, 10.0]);
        assert_eq!(bottoms(vec![line(0.0), line(40.0)]), [10.0, 50.0]);
        assert_eq!(bottoms(vec![]), [0.0; 0]);
    }
}
