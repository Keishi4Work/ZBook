use crate::actions::{ContinueReading, MarkFinished, OpenItem, OpenProgress, Place, keys};
use crate::model::Models;
use crate::service::{DocStatus, ItemId, PdfItem, ProjectData};
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, TextStep, metrics, theme};
use crate::ui::{Button, Wood, group_title, icon, kind_icon, link, read_map, wood};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Render, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
    relative,
};
use gpui_kit::TestSupportExt;
use gpui_kit::base::ObservedElement;
use zbook_core::workspace::TabKind;

/// Số ghi chú hiện trên trang tổng quan.
const RECENT_NOTES: usize = 3;

/// Trang tổng quan của project, focus sẵn ở nút Đọc tiếp.
pub struct Home {
    models: Models,
    resume: FocusHandle,
}

impl Focusable for Home {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.resume.clone()
    }
}

impl Home {
    pub fn new(models: Models, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.layout, |_, _, cx| cx.notify()).detach();
        Self {
            models,
            resume: cx.focus_handle(),
        }
    }

    fn title(&self, project: &ProjectData, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let library = self.models.library.read(cx);
        let (read, total) = library.totals();
        let fresh = read == 0;
        let sub = if fresh {
            div().child(s::fresh_summary(project.pdfs.len(), total))
        } else {
            div()
                .h_row()
                .gap(px(space::S4))
                .child(format!("{}.", s::read_of(read, total)))
                .when(project.expressed > 0, |d| {
                    d.child(s::expressed(project.expressed))
                })
                .child(link(
                    "see-progress",
                    s::SEE_PROGRESS,
                    cx,
                    cx.listener(|this, _, window, cx| {
                        this.models.dispatch(OpenProgress, window, cx)
                    }),
                ))
        };
        div()
            .flex()
            .items_end()
            .px(px(space::S8 + space::S2))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text(text::NOTE_H1)
                            .truncate()
                            .child(project.summary.name.clone()),
                    )
                    .child(sub.mt(px(space::S4)).tabular().text_color(t.text_secondary)),
            )
            .when(fresh && !project.pdfs.is_empty(), |d| {
                d.child(
                    Button::new("start", s::START_READING)
                        .primary()
                        .icon(IconName::BookOpen)
                        .key(keys::CONFIRM)
                        .track_focus(&self.resume)
                        .on_click(self.go_on(cx)),
                )
            })
    }

    fn go_on(&self, cx: &Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        cx.listener(|this, _, window, cx| this.models.dispatch(ContinueReading, window, cx))
    }

    /// Thẻ Đọc tiếp. `None` khi chưa có bố cục nào để dựng lại.
    fn resume_card(&self, project: &ProjectData, cx: &Context<Self>) -> Option<Div> {
        let t = theme(cx);
        let library = self.models.library.read(cx);
        let layout = self.models.layout.read(cx);
        let tabs: Vec<TabKind> = (0..layout.panes().len())
            .filter_map(|i| Some(layout.active_in(i)?.kind))
            .collect();
        let first = *tabs.first()?;
        let session = project.last_session.as_ref();
        let heading: SharedString = session
            .and_then(|s| s.heading.clone())
            .unwrap_or_else(|| library.tab_title(first));
        let now = library.service.now();
        let files = tabs.iter().map(|kind| {
            let page = match kind {
                TabKind::Pdf(id) => library.pdf(*id).and_then(|p| p.last_page),
                _ => None,
            };
            div()
                .h_row()
                .gap(px(space::S8))
                .child(kind_icon(*kind, size::ICON, cx))
                .child(div().min_w_0().truncate().child(library.tab_title(*kind)))
                .children(page.map(|p| {
                    div()
                        .flex_none()
                        .tabular()
                        .text_color(t.text_tertiary)
                        .child(s::page(p.display()))
                }))
        });
        Some(
            div()
                .flex()
                .rounded(px(radius::CARD))
                .border_1()
                .border_color(t.border_subtle)
                .bg(t.bg_surface)
                .overflow_hidden()
                .child(self.preview(&tabs, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .v_stack()
                        .p(px(space::S20))
                        .border_l_1()
                        .border_color(t.border_subtle)
                        .children(session.map(|session| {
                            div()
                                .text(text::LABEL)
                                .text_color(t.text_secondary)
                                .child(s::last_time(session.at_ms, &now))
                        }))
                        .child(
                            div()
                                .mt(px(space::S6))
                                .text(text::NOTE_H3)
                                .line_clamp(2)
                                .child(heading),
                        )
                        .child(
                            div()
                                .v_stack()
                                .gap(px(space::S6))
                                .mt(px(space::S8 + space::S2))
                                .children(files),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("resume", s::CONTINUE)
                                .primary()
                                .icon(IconName::BookOpen)
                                .key(keys::CONFIRM)
                                .height(metrics::RESUME_BUTTON)
                                .wide()
                                .track_focus(&self.resume)
                                .on_click(self.go_on(cx)),
                        ),
                ),
        )
    }

    /// Bố cục lần trước thu nhỏ. Ảnh thật của trang có từ M2, khi có PDF để chụp.
    fn preview(&self, tabs: &[TabKind], cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let z = metrics::PREVIEW_ZOOM;
        let library = self.models.library.read(cx);
        let layout = self.models.layout.read(cx);
        let focused = layout.workspace.focused();
        let small = TextStep {
            size: text::UI.size * z,
            line: text::UI.line * z,
            weight: 500.0,
        };
        let line = |part: f32, tall: f32, ink: gpui::Hsla| {
            div()
                .w(relative(part))
                .h(px(metrics::PAPER_LINE_H * tall * z))
                .rounded(px(space::S2 / 2.0))
                .bg(ink)
        };
        let panes = tabs.iter().enumerate().map(|(i, kind)| {
            let share = match (tabs.len(), i) {
                (1, _) => 1.0,
                (_, 0) => layout.split,
                _ => 1.0 - layout.split,
            };
            let note = matches!(kind, TabKind::Note(_));
            let ink = t.skeleton();
            let lines = metrics::PAPER_LINES
                .iter()
                .cycle()
                .take(metrics::PAPER_LINES.len() * 2)
                .map(|part| line(*part, 1.0, ink));
            let sheet = div()
                .v_stack()
                .gap(px(metrics::PAPER_LINE_GAP * z))
                .child(line(0.5, 1.6, ink))
                .children(lines);
            let page = if note {
                sheet
                    .size_full()
                    .px(px(metrics::NOTE_PAD_X * z))
                    .py(px(metrics::NOTE_PAD_Y * z))
            } else {
                div()
                    .size_full()
                    .flex()
                    .justify_center()
                    .bg(t.bg_sunken)
                    .pt(px(metrics::PAPER_GAP * z))
                    .child(
                        sheet
                            .w(relative(metrics::PREVIEW_PAGE_W))
                            .h_full()
                            .px(px(metrics::PAPER_PAD_X * z))
                            .py(px(metrics::PAPER_PAD_Y * z))
                            .bg(if t.dark { t.bg_raised } else { t.paper }),
                    )
            };
            div()
                .w(relative(share))
                .h_full()
                .v_stack()
                .overflow_hidden()
                .when(i > 0, |d| d.border_l_1().border_color(t.border_subtle))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .h_row()
                        .gap(px(space::S8 * z))
                        .h(px((size::TABS - space::S4) * z))
                        .px(px(space::S12 * z))
                        .bg(t.bg_chrome)
                        .border_b_1()
                        .border_color(t.border_subtle)
                        .text(small)
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(metrics::TAB_LINE * 0.6))
                                .bg(if i == focused {
                                    t.accent
                                } else {
                                    t.border_control
                                }),
                        )
                        .child(kind_icon(*kind, metrics::ICON_SM * z, cx))
                        .child(div().truncate().child(library.tab_title(*kind))),
                )
                .child(div().flex_1().min_h_0().overflow_hidden().child(page))
        });
        div()
            .flex()
            .flex_none()
            .w(px(metrics::PREVIEW_W))
            .h(px(metrics::PREVIEW_H))
            .overflow_hidden()
            .children(panes)
    }

    fn row(
        &self,
        item: ItemId,
        title: SharedString,
        middle: Option<AnyElement>,
        trailing: AnyElement,
        cx: &Context<Self>,
    ) -> ObservedElement<Stateful<Div>> {
        let t = theme(cx);
        let hover = t.bg_hover;
        let ring = t.focus_ring();
        let id: (&'static str, usize) = match item {
            ItemId::Pdf(id) => ("home-pdf", id.0 as usize),
            ItemId::Note(id) => ("home-note", id.0 as usize),
        };
        let meta = if item.is_pdf() {
            metrics::HOME_META_W
        } else {
            metrics::HOME_NOTE_META_W
        };
        div()
            .id(id)
            .test_support()
            .role(Role::Button)
            .aria_label(title.clone())
            .tab_index(0)
            .h_row()
            .w_full()
            .gap(px(space::S12))
            .h(px(metrics::HOME_ROW))
            .pl(px(space::S8 + space::S2))
            .pr(px(space::S8))
            .rounded(px(radius::CONTROL))
            .hover(move |d| d.bg(hover))
            .focus_visible(move |d| d.shadow(ring))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                let place = if event.modifiers().alt {
                    Place::Beside
                } else {
                    Place::Focused
                };
                this.models.dispatch(
                    OpenItem {
                        item,
                        place,
                        keep: true,
                    },
                    window,
                    cx,
                );
            }))
            .child(kind_icon(item, size::ICON, cx))
            .child(
                div()
                    .flex_none()
                    .w(px(metrics::HOME_NAME_W))
                    .truncate()
                    .child(title),
            )
            .child(div().flex_1().min_w_0().children(middle))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .flex_none()
                    .w(px(meta))
                    .text(text::LABEL)
                    .tabular()
                    .whitespace_nowrap()
                    .text_color(t.text_secondary)
                    .child(trailing),
            )
    }

    fn pdf_row(&self, pdf: &PdfItem, cx: &Context<Self>) -> ObservedElement<Stateful<Div>> {
        let t = theme(cx);
        let total = pdf.page_count;
        let all_read = total.is_some_and(|n| n > 0 && pdf.read_pages() >= n);
        let map = total.filter(|_| pdf.read_pages() > 0).map(|n| {
            let last = pdf.last_page.map(|p| p.display()).filter(|_| !all_read);
            read_map(&pdf.read, n, last, cx).into_any_element()
        });
        let id = pdf.id;
        let plain = |label: String| div().child(label).into_any_element();
        let trailing = match (&pdf.status, total, pdf.last_page) {
            (DocStatus::Missing, ..) => div()
                .text_color(t.warning)
                .child(s::FILE_MISSING)
                .into_any_element(),
            (DocStatus::Changed, ..) => div()
                .text_color(t.warning)
                .child(s::FILE_CHANGED)
                .into_any_element(),
            (DocStatus::DriveOff(name), ..) => plain(s::drive(name)),
            (DocStatus::Checking, ..) => plain(s::CHECKING.to_owned()),
            (DocStatus::Queued, ..) => plain(s::QUEUED.to_owned()),
            (DocStatus::Locked, ..) => plain(s::NEEDS_PASSWORD.to_owned()),
            (DocStatus::Broken(_), ..) => div()
                .text_color(t.warning)
                .child(s::FILE_BROKEN)
                .into_any_element(),
            _ if pdf.finished => div()
                .h_row()
                .gap(px(space::S4))
                .child(icon(IconName::Check, metrics::ICON_SM, t.success))
                .child(s::DONE)
                .into_any_element(),
            _ if all_read => div()
                .h_row()
                .gap(px(space::S4))
                .child(div().text_color(t.text_tertiary).child(s::ALL_READ))
                .child(link(
                    ("finish", id.0 as usize),
                    s::MARK_DONE,
                    cx,
                    cx.listener(move |this, _, window, cx| {
                        this.models.dispatch(MarkFinished(id), window, cx)
                    }),
                ))
                .into_any_element(),
            (DocStatus::Ocr { done, total }, _, None) => plain(s::ocr(*done, *total)),
            (_, Some(total), Some(page)) => plain(s::page_of(page.display(), total)),
            // Cả project chưa bắt đầu thì đầu trang đã nói rồi, hàng chỉ còn số trang
            (_, Some(total), None) if self.models.library.read(cx).totals().0 == 0 => {
                plain(s::pages(total))
            }
            _ => plain(s::not_started(total)),
        };
        self.row(ItemId::Pdf(id), pdf.title.clone(), map, trailing, cx)
    }
}

fn section(title: &'static str) -> Div {
    div().v_stack().child(
        div()
            .h_row()
            .h(px(size::ROW))
            .px(px(space::S8 + space::S2))
            .child(group_title(title)),
    )
}

impl Render for Home {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(project) = self.models.library.read(cx).current.clone() else {
            return div();
        };
        let t = theme(cx);
        let library = self.models.library.read(cx);
        let now = library.service.now();
        let fresh = library.totals().0 == 0;
        let (top, gap) = if fresh {
            (metrics::HOME_TOP_NEW, metrics::HOME_GAP_NEW)
        } else {
            (metrics::HOME_TOP, metrics::HOME_GAP)
        };
        let mut notes: Vec<_> = project.notes.iter().collect();
        notes.sort_by_key(|n| std::cmp::Reverse(n.modified_ms));
        let scan = project
            .pdfs
            .iter()
            .find(|p| matches!(p.status, DocStatus::Ocr { .. }))
            .filter(|_| fresh);

        let page = div()
            .id("home")
            .size_full()
            .overflow_y_scroll()
            .text(text::UI)
            // Bấm vào nền thì bàn phím vẫn ở nút Đọc tiếp
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.resume, cx)),
            )
            .child(
                div()
                    .v_stack()
                    .gap(px(gap))
                    .w_full()
                    .max_w(px(metrics::HOME_W + 2.0 * space::S32))
                    .mx_auto()
                    .px(px(space::S32))
                    .pt(px(top))
                    .pb(px(space::S32))
                    .child(self.title(&project, cx))
                    .when(!fresh, |d| d.children(self.resume_card(&project, cx)))
                    .when(!project.pdfs.is_empty(), |d| {
                        d.child(
                            section(s::PDF)
                                .children(project.pdfs.iter().map(|p| self.pdf_row(p, cx))),
                        )
                    })
                    .when(!notes.is_empty(), |d| {
                        d.child(section(s::RECENT_NOTES).children(
                            notes.iter().take(RECENT_NOTES).map(|n| {
                                let day = div().child(s::day(n.modified_ms, &now));
                                self.row(
                                    ItemId::Note(n.id),
                                    n.title.clone(),
                                    None,
                                    day.into_any_element(),
                                    cx,
                                )
                            }),
                        ))
                    })
                    .children(scan.map(|pdf| {
                        div()
                            .flex()
                            .gap(px(space::S8 + space::S2))
                            .px(px(space::S8 + space::S2))
                            .text_color(t.text_secondary)
                            .child(icon(IconName::ScanText, size::ICON, t.accent))
                            .child(
                                div()
                                    .max_w(px(metrics::WELCOME_W))
                                    .child(s::ocr_note(&pdf.title)),
                            )
                    })),
            );
        // Tấm nền đứng yên khi cuộn
        div()
            .relative()
            .size_full()
            .bg(t.bg_surface)
            .children(wood(Wood::Desk, cx))
            .child(page)
    }
}
