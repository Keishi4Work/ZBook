//! Đoạn vừa tới từ một trích dẫn: viền màu nhấn giữ một lúc rồi mờ dần (docs/ui/note.md, "Đi lại giữa ghi chú và nguồn").

use super::{PageChars, PdfView, Selection, paper_bg};
use crate::service::PaperTheme;
use crate::theme::tokens::motion::{FLASH_FADE_MS, FLASH_HOLD_MS};
use crate::theme::{Theme, metrics};
use gpui::{Bounds, Context, Hsla, Pixels, Window, px};
use std::time::{Duration, Instant};
use zbook_core::anchor::TextPos;

const HOLD: Duration = Duration::from_millis(FLASH_HOLD_MS);
const FADE: Duration = Duration::from_millis(FLASH_FADE_MS);

pub(super) struct Flash {
    selection: Selection,
    /// `None`: trang chưa có chữ nên chưa vẽ được, chưa tính giờ.
    pub since: Option<Instant>,
    /// Từ 1 xuống 0.
    strength: f32,
}

impl Flash {
    pub fn new((anchor, head): (TextPos, TextPos)) -> Self {
        Self {
            selection: Selection { anchor, head },
            since: None,
            strength: 1.0,
        }
    }
}

/// Còn sáng bao nhiêu sau `past`. `None`: tắt.
fn strength(past: Duration, still: bool) -> Option<f32> {
    if past >= HOLD + FADE {
        return None;
    }
    let faded = past.saturating_sub(HOLD).as_secs_f32() / FADE.as_secs_f32();
    Some(if still { 1.0 } else { 1.0 - faded })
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
        let now = cx.background_executor().now();
        let since = match flash.since {
            Some(since) => since,
            None if self.texts.get(&page).and_then(PageChars::ready).is_some() => {
                *flash.since.insert(now)
            }
            None => return,
        };
        match strength(now - since, cx.reduce_motion()) {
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
        let Some(flash) = self.flash.as_ref().filter(|f| f.since.is_some()) else {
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
    fn holds_then_fades_then_ends() {
        let at = |ms| strength(Duration::from_millis(ms), false);
        assert_eq!((at(0), at(FLASH_HOLD_MS)), (Some(1.0), Some(1.0)));
        let half = at(FLASH_HOLD_MS + FLASH_FADE_MS / 2).unwrap();
        assert!((half - 0.5).abs() < 0.01, "{half}");
        assert_eq!(at(FLASH_HOLD_MS + FLASH_FADE_MS), None);
        // Tắt chuyển động: không mờ dần, chỉ biến mất
        let still = strength(Duration::from_millis(FLASH_HOLD_MS + 400), true);
        assert_eq!(still, Some(1.0));
    }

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
