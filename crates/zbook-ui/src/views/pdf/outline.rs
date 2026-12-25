//! Mục lục nằm cạnh trang (PDF-09, ui/pdf.md mục 2).

use super::{PdfView, ViewAnchor};
use crate::actions::{Cancel, OUTLINE, RowDown, RowFold, RowOpen, RowUnfold, RowUp};
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, TextStep, inset, metrics, theme};
use crate::ui::menu::float;
use crate::ui::{IconButton, Tip, icon};
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Render, ScrollStrategy, SharedString, StatefulInteractiveElement,
    Styled, UniformListScrollHandle, Window, accesskit::Role, div, prelude::FluentBuilder, px,
    uniform_list,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::scroll::Scrollbar;
use std::collections::HashSet;
use std::ops::Range;
use zbook_core::PageIx;

/// Một mục trong mục lục của file.
#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub title: SharedString,
    pub level: u8,
    /// `None`: mục không dẫn tới trang nào trong file.
    pub page: Option<PageIx>,
    /// Phần của trang nằm trên mục này.
    pub y: f32,
}

impl Heading {
    fn at(&self) -> Option<ViewAnchor> {
        self.page.map(|page| ViewAnchor {
            page,
            y_frac: self.y.into(),
        })
    }
}

/// Cây mục lục: mục nào đang mở, hàng nào đang hiện.
#[derive(Default)]
struct Tree {
    items: Vec<Heading>,
    parents: Vec<Option<usize>>,
    /// Mục người dùng tự mở.
    opened: HashSet<usize>,
    /// Mục chứa chỗ đang đọc thì tự mở, trừ khi người dùng vừa gập nó.
    folded: HashSet<usize>,
    /// Mục đang đọc.
    now: Option<usize>,
    /// Các mục đang hiện, từ trên xuống.
    rows: Vec<usize>,
}

impl Tree {
    fn new(items: Vec<Heading>) -> Self {
        let mut above: Vec<usize> = Vec::new();
        let mut parents = Vec::with_capacity(items.len());
        for (i, item) in items.iter().enumerate() {
            while above.last().is_some_and(|&a| items[a].level >= item.level) {
                above.pop();
            }
            parents.push(above.last().copied());
            above.push(i);
        }
        let mut tree = Self {
            items,
            parents,
            ..Self::default()
        };
        // Nhiều file bọc cả mục lục trong một mục mang tên sách
        if tree.parents.iter().filter(|p| p.is_none()).count() == 1 {
            tree.opened.insert(0);
        }
        tree.lay_out();
        tree
    }

    fn has_children(&self, i: usize) -> bool {
        self.parents.get(i + 1) == Some(&Some(i))
    }

    fn above(&self, i: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(self.parents[i], |&i| self.parents[i])
    }

    fn is_open(&self, i: usize) -> bool {
        let reading = || (self.now).is_some_and(|now| now == i || self.above(now).any(|a| a == i));
        self.opened.contains(&i) || !self.folded.contains(&i) && reading()
    }

    fn set_open(&mut self, i: usize, open: bool) {
        if open {
            self.opened.insert(i);
            self.folded.remove(&i);
        } else {
            self.opened.remove(&i);
            self.folded.insert(i);
        }
        self.lay_out();
    }

    fn lay_out(&mut self) {
        let mut shown = vec![false; self.items.len()];
        let mut rows = Vec::new();
        for i in 0..self.items.len() {
            shown[i] = self.parents[i].is_none_or(|p| shown[p] && self.is_open(p));
            if shown[i] {
                rows.push(i);
            }
        }
        self.rows = rows;
    }

    /// Mục chứa một chỗ trong file: mục bắt đầu gần đó nhất mà không ở sau nó. Không dựa vào thứ tự trong mục lục,
    /// vì có sách để mục trỏ ngược lên đầu ở cuối danh sách.
    fn at(&self, here: ViewAnchor) -> Option<usize> {
        let order = |a: &ViewAnchor, b: &ViewAnchor| {
            (a.page.cmp(&b.page)).then(a.y_frac.total_cmp(&b.y_frac))
        };
        let starts = self.items.iter().enumerate();
        let before = starts
            .filter_map(|(i, item)| Some((i, item.at()?)))
            .filter(|(_, at)| order(at, &here).is_le());
        before.max_by(|(_, a), (_, b)| order(a, b)).map(|(i, _)| i)
    }

    /// Mục đầu tiên bắt đầu trên một trang, không có thì mục đã bắt đầu từ trước.
    fn on(&self, page: PageIx) -> Option<usize> {
        let starts = |item: &Heading| item.page == Some(page);
        (self.items.iter().position(starts)).or_else(|| self.at(ViewAnchor { page, y_frac: 0.0 }))
    }

    /// Hàng của một mục, hoặc của mục gần nhất đang hiện chứa nó.
    fn row(&self, i: usize) -> Option<usize> {
        (std::iter::once(i).chain(self.above(i))).find_map(|i| self.rows.binary_search(&i).ok())
    }
}

pub enum OutlineEvent {
    /// Tới mục thứ mấy, ở chỗ nào.
    Go(usize, ViewAnchor),
    Close,
}

pub struct Outline {
    /// `None`: việc nền chưa đọc xong mục lục của file.
    tree: Option<Tree>,
    focus: FocusHandle,
    cursor: Option<usize>,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<OutlineEvent> for Outline {}

impl Outline {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            tree: None,
            focus: cx.focus_handle(),
            cursor: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn is_loaded(&self) -> bool {
        self.tree.is_some()
    }

    pub fn set(&mut self, items: Vec<Heading>, cx: &mut Context<Self>) {
        self.tree = Some(Tree::new(items));
        self.cursor = None;
        cx.notify();
    }

    pub fn find(&self, here: ViewAnchor) -> Option<usize> {
        self.tree.as_ref()?.at(here)
    }

    pub fn now(&self) -> Option<usize> {
        self.tree.as_ref()?.now
    }

    /// Mục sẽ gặp khi tới một trang, để nói trước sắp tới đâu.
    pub fn title_on(&self, page: PageIx) -> Option<SharedString> {
        let tree = self.tree.as_ref()?;
        Some(tree.items[tree.on(page)?].title.clone())
    }

    /// Các hàng đang hiện, cho test.
    pub fn rows(&self) -> Vec<SharedString> {
        let title = |tree: &Tree, i: &usize| tree.items[*i].title.clone();
        (self.tree.iter())
            .flat_map(|tree| tree.rows.iter().map(|i| title(tree, i)))
            .collect()
    }

    /// Đang đọc mục `i`: tô nó, mở các mục chứa nó, đưa nó vào vùng nhìn.
    pub fn follow(&mut self, i: Option<usize>, cx: &mut Context<Self>) {
        let Some(tree) = self.tree.as_mut().filter(|tree| tree.now != i) else {
            return;
        };
        tree.now = i;
        tree.folded.clear();
        tree.lay_out();
        self.show(i);
        cx.notify();
    }

    fn show(&self, i: Option<usize>) {
        if let Some(row) = i.and_then(|i| self.tree.as_ref()?.row(i)) {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(tree) = &self.tree else { return };
        let Some(last) = tree.rows.len().checked_sub(1) else {
            return;
        };
        let row = match self.cursor.and_then(|i| tree.row(i)) {
            Some(row) => row.saturating_add_signed(by).min(last),
            None => tree.now.and_then(|i| tree.row(i)).unwrap_or(0),
        };
        self.cursor = Some(tree.rows[row]);
        self.show(self.cursor);
        cx.notify();
    }

    /// Như cây file: `→` mở rồi vào mục con, `←` gập rồi ra mục cha.
    fn fold(&mut self, open: bool, cx: &mut Context<Self>) {
        let Some(tree) = &mut self.tree else { return };
        let Some(i) = self.cursor.or(tree.now) else {
            return;
        };
        self.cursor = Some(i);
        let can = tree.has_children(i);
        match (open, can && tree.is_open(i)) {
            (true, false) if can => tree.set_open(i, true),
            (true, true) => self.cursor = Some(i + 1),
            (false, true) => tree.set_open(i, false),
            (false, false) => self.cursor = tree.parents[i].or(Some(i)),
            (true, false) => {}
        }
        self.show(self.cursor);
        cx.notify();
    }

    fn toggle(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(tree) = &mut self.tree {
            tree.set_open(i, !tree.is_open(i));
            cx.notify();
        }
    }

    fn go(&mut self, i: usize, cx: &mut Context<Self>) {
        let at = (self.tree.as_ref()).and_then(|tree| tree.items[i].at());
        self.cursor = Some(i);
        match at {
            Some(at) => cx.emit(OutlineEvent::Go(i, at)),
            // Mục chỉ để gom nhóm
            None => self.toggle(i, cx),
        }
        cx.notify();
    }

    fn row(&self, i: usize, focused: bool, window: &Window, cx: &Context<Self>) -> AnyElement {
        let Some(tree) = &self.tree else {
            return div().into_any_element();
        };
        let t = theme(cx);
        let item = &tree.items[i];
        let (on, open) = (tree.now == Some(i), tree.is_open(i));
        let depth = tree.above(i).count().min(metrics::OUTLINE_DEPTH);
        let arrow = div().h_row().flex_none().size(px(metrics::ICON_SM));
        let arrow = if tree.has_children(i) {
            let sign = match open {
                true => IconName::ChevronDown,
                false => IconName::ChevronRight,
            };
            arrow
                .id(("fold-heading", i))
                .test_support()
                .role(Role::Button)
                .aria_label(s::fold_heading(open, &item.title))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle(i, cx);
                }))
                .child(icon(sign, metrics::ICON_SM, t.text_tertiary))
                .into_any_element()
        } else {
            arrow.into_any_element()
        };
        // Tên bị cắt thì rê chuột để đọc hết
        let indent = depth as f32 * metrics::OUTLINE_INDENT;
        let page = item.page.map(|page| page.display().to_string());
        let number = (page.clone()).map_or(0.0, |p| space::S4 + width(p, text::SMALL, window));
        let room = metrics::OUTLINE_TITLE_W - indent - number;
        let cut = width(item.title.clone(), text::UI, window) > room;
        let hover = t.bg_hover;
        let quiet = if on {
            t.text_secondary
        } else {
            t.text_tertiary
        };
        let row = div()
            .id(("heading", i))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(item.title.clone())
            .aria_selected(on)
            .when(tree.has_children(i), |d| d.aria_expanded(open))
            .h_row()
            .h(px(size::ROW))
            .gap(px(space::S4))
            .pl(px(space::S6 + indent))
            .pr(px(space::S8))
            .rounded(px(radius::ROW))
            .map(|d| match on {
                true => d.bg(t.bg_selected),
                false => d.hover(move |d| d.bg(hover)),
            })
            .when(focused && self.cursor == Some(i), |d| {
                d.shadow(inset(t.accent, metrics::FOCUS_LINE))
            })
            .when(cut, |d| d.tooltip(Tip::build(item.title.clone(), None)))
            .on_click(cx.listener(move |this, _, _, cx| this.go(i, cx)))
            .child(arrow)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(on, |d| d.medium())
                    .child(item.title.clone()),
            )
            .children(page.map(|page| {
                div()
                    .flex_none()
                    .text(text::SMALL)
                    .tabular()
                    .text_color(quiet)
                    .child(page)
            }));
        div()
            .h(px(metrics::ROW_STEP))
            .px(px(metrics::LIST_PAD))
            .child(row)
            .into_any_element()
    }

    fn list(&self, count: usize, cx: &Context<Self>) -> Div {
        let rows = cx.processor(|this, range: Range<usize>, window, cx| {
            let focused = this.focus.is_focused(window);
            let rows = this.tree.as_ref().map_or(&[][..], |tree| &tree.rows[range]);
            (rows.iter())
                .map(|i| this.row(*i, focused, window, cx))
                .collect::<Vec<_>>()
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                uniform_list("headings", count, rows)
                    .track_scroll(&self.scroll)
                    .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.scroll)),
            )
    }
}

impl Render for Outline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let count = self.tree.as_ref().map(|tree| tree.rows.len());
        let note = match count {
            None => Some(s::OUTLINE_LOADING),
            Some(0) => Some(s::NO_OUTLINE),
            Some(_) => None,
        };
        let close = IconButton::new("close-outline", IconName::X, s::CLOSE_OUTLINE)
            .small()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(OutlineEvent::Close)));
        div()
            .id("outline-panel")
            .test_support()
            .role(Role::Tree)
            .aria_label(s::OUTLINE)
            .track_focus(&self.focus)
            .key_context(OUTLINE)
            .on_action(cx.listener(|this, _: &RowUp, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &RowDown, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &RowFold, _, cx| this.fold(false, cx)))
            .on_action(cx.listener(|this, _: &RowUnfold, _, cx| this.fold(true, cx)))
            .on_action(cx.listener(|this, _: &RowOpen, _, cx| {
                let now = this.tree.as_ref().and_then(|tree| tree.now);
                if let Some(i) = this.cursor.or(now) {
                    this.go(i, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(OutlineEvent::Close)))
            .w(px(metrics::OUTLINE_W))
            .h_full()
            .v_stack()
            .bg(t.bg_surface)
            .border_r_1()
            .border_color(t.border_subtle)
            .text(text::UI)
            .child(
                div()
                    .h_row()
                    .flex_none()
                    .h(px(metrics::OUTLINE_HEAD))
                    .pl(px(space::S12 + space::S2))
                    .pr(px(space::S6))
                    .child(
                        div()
                            .flex_1()
                            .text(text::LABEL)
                            .semibold()
                            .child(s::OUTLINE),
                    )
                    .child(close),
            )
            .children(note.map(|note| {
                div()
                    .id("outline-note")
                    .test_support()
                    .role(Role::Label)
                    .aria_label(note)
                    .px(px(space::S12 + space::S2))
                    .py(px(space::S4))
                    .text_color(t.text_secondary)
                    .child(note)
            }))
            .children(count.filter(|n| *n > 0).map(|n| self.list(n, cx)))
    }
}

/// Bề rộng một dòng chữ với phông đang dùng.
fn width(line: impl Into<SharedString>, step: TextStep, window: &Window) -> f32 {
    let line = line.into();
    let run = window.text_style().to_run(line.len());
    let shaped = (window.text_system()).shape_line(line, px(step.size), &[run], None);
    shaped.width.into()
}

/// Mục lục nổi đè lên trang khi pane hẹp.
pub(super) fn floating(outline: Entity<Outline>, cx: &Context<PdfView>) -> Div {
    float(cx)
        .absolute()
        .left_0()
        .top_0()
        .bottom_0()
        .rounded(px(0.0))
        .occlude()
        .child(outline)
}

pub(super) fn create(cx: &mut Context<PdfView>) -> Entity<Outline> {
    let outline = cx.new(Outline::new);
    cx.observe(&outline, |_, _, cx| cx.notify()).detach();
    outline
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(items: &[(u8, u32)]) -> Tree {
        let heading = |(i, &(level, page)): (usize, &(u8, u32))| Heading {
            title: i.to_string().into(),
            level,
            page: Some(PageIx(page)),
            y: 0.0,
        };
        Tree::new(items.iter().enumerate().map(heading).collect())
    }

    fn at(page: u32) -> ViewAnchor {
        ViewAnchor {
            page: PageIx(page),
            y_frac: 0.5,
        }
    }

    #[test]
    fn only_the_chapter_being_read_opens_by_itself() {
        let mut t = tree(&[(0, 0), (1, 0), (1, 5), (2, 6), (0, 9), (1, 9), (1, 12)]);
        assert_eq!(t.rows, [0, 4]);
        for (page, rows) in [(6, &[0, 1, 2, 3, 4][..]), (12, &[0, 4, 5, 6])] {
            t.now = t.at(at(page));
            t.lay_out();
            assert_eq!(t.rows, rows, "trang {page}");
        }
        // Gập chương đang đọc, mở chương khác
        t.set_open(4, false);
        t.set_open(0, true);
        assert_eq!(t.rows, [0, 1, 2, 4]);
        assert_eq!(t.row(6), Some(3), "mục đang ẩn thì chỉ vào chương của nó");
        assert_eq!((t.on(PageIx(9)), t.on(PageIx(10))), (Some(4), Some(5)));
    }

    #[test]
    fn odd_files_still_make_a_tree() {
        // Bọc trong tên sách, nhảy cóc cấp, rồi lùi về cấp chưa từng có
        let t = tree(&[(0, 0), (2, 1), (3, 2), (1, 3)]);
        assert_eq!(t.parents, [None, Some(0), Some(1), Some(0)]);
        assert_eq!(t.rows, [0, 1, 3]);
        // Mục cuối trỏ ngược lên đầu sách không giành mất chương đang đọc
        let t = tree(&[(0, 1), (0, 40), (1, 45), (0, 60), (0, 2)]);
        assert_eq!((t.at(at(47)), t.at(at(3))), (Some(2), Some(4)));
        // Chương và mục đầu của nó cùng một chỗ thì là mục
        assert_eq!(tree(&[(0, 5), (1, 5)]).at(at(5)), Some(1));
        let t = tree(&[(1, 4), (0, 6)]);
        assert_eq!((t.parents[1], t.at(at(2))), (None, None));
        assert!(tree(&[]).rows.is_empty());
    }
}
