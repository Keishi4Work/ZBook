//! Cờ ở lề trái tại các đoạn đã đánh dấu còn vướng (PRO-05).

use super::cards::too_long;
use super::quotes::{MarginMark, free_top};
use super::{PdfView, Selection};
use crate::actions::{MarkStuck, SetStuck};
use crate::model::library::Library;
use crate::service::StuckMark;
use crate::strings as s;
use crate::theme::IconName;
use gpui::{AnyElement, Context, Task, Window};
use zbook_core::tuning::ANCHOR_MAX_PAGES;

#[derive(Default)]
pub(super) struct Stuck {
    list: Vec<StuckMark>,
    /// [`Library::passages_version`] lúc đọc `list`.
    version: u64,
    loading: Option<Task<()>>,
}

impl Stuck {
    pub fn outdated(&self, library: &Library) -> bool {
        self.version != library.passages_version
    }

    /// Dấu của đúng đoạn này.
    pub fn at(&self, selection: Selection) -> Option<i64> {
        let span = selection.ordered();
        let same = self.list.iter().find(|m| (m.start, m.end) == span);
        same.map(|m| m.id)
    }
}

impl From<&StuckMark> for Selection {
    fn from(mark: &StuckMark) -> Self {
        let (anchor, head) = (mark.start, mark.end);
        Self { anchor, head }
    }
}

impl PdfView {
    /// Đọc lại từ kho: lúc mở, khi có dấu đổi, và khi chữ của trang vừa được nhận dạng lại.
    pub(super) fn load_stuck(&mut self, cx: &mut Context<Self>) {
        self.stuck.version = self.models.library.read(cx).passages_version;
        let marks = self.models.service.stuck(self.doc, cx);
        self.stuck.loading = Some(cx.spawn(async move |this, cx| {
            let marks = marks.await;
            this.update(cx, |this, cx| match marks {
                Ok(marks) => {
                    this.stuck.list = marks;
                    cx.notify();
                }
                Err(error) => eprintln!("zbook: không đọc được các đoạn còn vướng: {error:#}"),
            })
            .ok();
        }));
    }

    /// Đánh dấu đoạn đang chọn, đã có dấu thì gỡ.
    pub(super) fn toggle_stuck(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.filter(|s| !s.is_empty()) else {
            return;
        };
        let marked = self.stuck.at(selection);
        if marked.is_none() && too_long(selection) {
            return self.error(s::stuck_too_long(ANCHOR_MAX_PAGES), window, cx);
        }
        self.selection = None;
        self.close_bars();
        self.keep_tab(cx);
        cx.notify();
        match marked {
            Some(passage) => {
                let stuck = false;
                (self.models).dispatch(SetStuck { passage, stuck }, window, cx);
            }
            None => {
                let mark = MarkStuck {
                    doc: self.doc,
                    span: selection.ordered(),
                    quote: String::new(),
                };
                self.models.dispatch(mark, window, cx);
            }
        }
    }

    /// Các cờ đang nhìn thấy, nhường chỗ cho dấu đã có ở lề. Bấm cờ thì đoạn được chọn lại, kèm thanh thao tác:
    /// hỏi tiếp, hoặc bỏ dấu.
    pub(super) fn stuck_layer(
        &self,
        taken: &mut Vec<(f32, f32)>,
        stops: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        for (at, mark) in self.stuck.list.iter().enumerate() {
            let selection = Selection::from(mark);
            let Some((left, middle)) = self.beside(selection) else {
                continue;
            };
            let flag = MarginMark {
                id: ("stuck-mark", at).into(),
                at: (left, free_top(taken, (left, middle))),
                icon: IconName::Flag,
                tint: |c| c.warning,
                label: s::STUCK_HERE.into(),
            };
            out.push(self.margin_mark(flag, stops, cx, move |this, window, cx| {
                this.models.enter_tab(this.tab.id, cx);
                this.selection = Some(selection);
                this.close_bars();
                this.bar = true;
                window.focus(&this.focus, cx);
                cx.notify();
            }));
        }
        out
    }
}
