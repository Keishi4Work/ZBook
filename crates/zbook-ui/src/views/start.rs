//! Trang chủ: lần đầu thì tạo project và cài thêm, sau đó là kệ sách của từng project. Chưa mở project nào nên không
//! có sidebar.

use super::project_menu::project_actions;
use super::setup;
use crate::actions::{CreateProject, OpenProject, OpenProjectFolder};
use crate::matcher;
use crate::model::Models;
use crate::model::drag::Source;
use crate::service::{Book, ProjectSummary, percent};
use crate::strings as s;
use crate::theme::tokens::{self, radius, space, text};
use crate::theme::{IconName, StyledExt, TextStep, ThemeMode, metrics, theme};
use crate::ui::wood::{resting, standing};
use crate::ui::{Button, IconButton, Wood, field, icon, link, progress, segmented, wood};
use gpui::{
    App, AppContext, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, ObjectFit, ParentElement, Render, RenderImage,
    StatefulInteractiveElement, Styled, StyledImage, Task, Window, accesskit::Role, div, img,
    prelude::FluentBuilder, px, relative,
};
use gpui_kit::TestSupportExt;
use gpui_kit::component::input::InputState;
use std::collections::HashMap;
use std::sync::Arc;
use zbook_core::{DocId, ProjectId};

const DAY_MS: i64 = 86_400_000;

/// Lọc theo lần mở gần nhất.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Opened {
    #[default]
    Any,
    Week,
    Month,
    /// Hơn 30 ngày, kể cả chưa mở lần nào.
    Older,
}

impl Opened {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Any, s::OPENED_ANY),
        (Self::Week, s::OPENED_WEEK),
        (Self::Month, s::OPENED_MONTH),
        (Self::Older, s::OPENED_OLDER),
    ];

    fn keeps(self, opened_ms: Option<i64>, now_ms: i64) -> bool {
        let days = opened_ms.map(|at| (now_ms - at) / DAY_MS);
        match self {
            Self::Any => true,
            Self::Week => days.is_some_and(|n| n < 7),
            Self::Month => days.is_some_and(|n| n < 30),
            Self::Older => days.is_none_or(|n| n >= 30),
        }
    }
}

/// Bìa của một bản nội dung. `None`: không vẽ được, dùng bìa chữ.
struct Cover {
    link: [u8; 8],
    image: Option<Arc<RenderImage>>,
}

pub struct Start {
    models: Models,
    create: FocusHandle,
    /// Project mở gần nhất, để Enter là học tiếp.
    first: FocusHandle,
    query: Entity<InputState>,
    pub opened: Opened,
    covers: HashMap<DocId, Cover>,
    drawing: Option<Task<()>>,
}

impl Focusable for Start {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.shown(cx).is_empty() {
            self.create.clone()
        } else {
            self.first.clone()
        }
    }
}

impl Start {
    pub fn new(models: Models, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.drag, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.library, |this, _, cx| {
            this.draw_covers(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&models.setup, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.ai, |_, _, cx| cx.notify()).detach();
        cx.observe(&models.prefs, |_, _, cx| cx.notify()).detach();
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(s::FIND_PROJECT));
        cx.observe(&query, |_, _, cx| cx.notify()).detach();
        Self {
            models,
            create: cx.focus_handle(),
            first: cx.focus_handle(),
            query,
            opened: Opened::default(),
            covers: HashMap::new(),
            drawing: None,
        }
    }

    /// Các project qua được ô tìm và bộ lọc, mở gần nhất đứng trước.
    pub fn shown(&self, cx: &App) -> Vec<ProjectSummary> {
        let library = self.models.library.read(cx);
        let now = library.service.now().timestamp().as_millisecond();
        let all = library.recent();
        if all.len() < metrics::GALLERY_FILTER_FROM {
            return all.into_iter().cloned().collect();
        }
        let kept: Vec<_> = (all.into_iter())
            .filter(|p| self.opened.keeps(p.opened_ms, now))
            .collect();
        let names: Vec<&str> = kept.iter().map(|p| p.name.as_ref()).collect();
        matcher::rank(&names, &self.query.read(cx).value())
            .into_iter()
            .map(|hit| kept[hit.index].clone())
            .collect()
    }

    /// Vẽ các bìa còn thiếu, từng cuốn một theo thứ tự trên màn hình.
    fn draw_covers(&mut self, cx: &mut Context<Self>) {
        if self.drawing.is_some() || self.models.library.read(cx).current.is_some() {
            return;
        }
        self.drawing = Some(cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, cx| {
                    let book = this.missing_cover(cx)?;
                    let draw = this.models.service.cover(book.id, cx);
                    Some((book, draw))
                });
                let Ok(Some((book, draw))) = next else {
                    break;
                };
                // Vẽ hỏng thì dùng bìa chữ, lần mở app sau thử lại
                let image = draw.await.ok().flatten();
                let link = book.link;
                let alive = this.update(cx, |this, cx| {
                    let old = this.covers.insert(book.id, Cover { link, image });
                    if let Some(old) = old.and_then(|c| c.image) {
                        cx.drop_image(old, None);
                    }
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
            this.update(cx, |this, _| this.drawing = None).ok();
        }));
    }

    fn missing_cover(&self, cx: &App) -> Option<Book> {
        let library = self.models.library.read(cx);
        // Đã vào một project: nhường luồng vẽ cho trang đang đọc
        if library.current.is_some() {
            return None;
        }
        let books = library.recent().into_iter().flat_map(|p| &p.books);
        books
            .filter(|b| b.ready)
            .find(|b| self.covers.get(&b.id).is_none_or(|c| c.link != b.link))
            .cloned()
    }

    fn drop_zone(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let zone = div()
            .v_stack()
            .items_center()
            .justify_center()
            .gap(px(space::S12))
            .h(px(metrics::WELCOME_DROP_H))
            .p(px(space::S16))
            .rounded(px(radius::CARD))
            .border_1()
            .border_dashed()
            .border_color(t.border_control)
            .text_color(t.text_secondary);
        match self.dragged(cx) {
            Some(n) => zone
                .border_color(t.accent)
                .bg(t.accent_soft)
                .text_color(t.text_primary)
                .child(icon(IconName::FolderPlus, metrics::ICON_LG, t.accent))
                .child(div().text(text::DIALOG_TITLE).child(s::DROP_CREATE))
                .child(div().text_color(t.text_secondary).child(s::pdf_count(n))),
            None => zone
                .child(icon(IconName::Upload, metrics::ICON_LG, t.text_secondary))
                .child(s::WELCOME_DROP),
        }
    }

    /// Số PDF đang được kéo từ ngoài vào.
    fn dragged(&self, cx: &App) -> Option<usize> {
        match &self.models.drag.read(cx).active.as_ref()?.source {
            Source::Files(paths) => Some(
                (paths.iter())
                    .filter(|p| super::drag_layer::is_pdf(p))
                    .count(),
            ),
            _ => None,
        }
    }

    fn buttons(&self, cx: &Context<Self>) -> Div {
        let create = Button::new("create-project", s::CREATE_PROJECT)
            .primary()
            .icon(IconName::Plus)
            .track_focus(&self.create)
            .on_click(
                cx.listener(|this, _, window, cx| this.models.dispatch(CreateProject, window, cx)),
            );
        let open = Button::new("open-folder", s::OPEN_FOLDER_SHORT)
            .icon(IconName::FolderOpen)
            .on_click(cx.listener(|this, _, window, cx| {
                this.models.dispatch(OpenProjectFolder, window, cx)
            }));
        div()
            .flex()
            .flex_none()
            .gap(px(space::S8))
            .child(create)
            .child(open)
    }

    /// Chưa có project nào.
    fn first_run(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let lead = TextStep {
            weight: text::UI.weight,
            line: space::S24,
            ..text::DIALOG_TITLE
        };
        let title = div()
            .child(
                div()
                    .text(text::NOTE_H1)
                    .mb(px(space::S8))
                    .child(s::WELCOME_TITLE),
            )
            .child(
                div()
                    .text(lead)
                    .text_color(t.text_secondary)
                    .child(s::WELCOME_BODY),
            );
        let more = div()
            .v_stack()
            .gap(px(space::S8))
            .child(div().semibold().child(s::SETUP))
            .child(setup::all(&self.models, cx));
        let private = div()
            .h_row()
            .gap(px(space::S6))
            .text(text::LABEL)
            .text_color(t.text_tertiary)
            .child(icon(IconName::HardDrive, metrics::ICON_SM, t.text_tertiary))
            .child(s::LOCAL_ONLY);
        div()
            .v_stack()
            .gap(px(space::S20))
            .w_full()
            .max_w(px(metrics::START_W))
            .child(title)
            .child(self.drop_zone(cx))
            .child(self.buttons(cx))
            .child(more)
            .child(private)
    }

    fn gallery(&self, width: f32, window: &Window, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let all = self.models.library.read(cx).projects.len();
        let shown = self.shown(cx);
        let title = div()
            .h_row()
            .gap(px(space::S16))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text(text::NOTE_H1)
                    .truncate()
                    .child(s::YOUR_PROJECTS),
            )
            .child(self.buttons(cx));
        let choose = cx.weak_entity();
        let filter = segmented(
            "opened",
            &Opened::ALL,
            self.opened,
            cx,
            move |opened, _, cx| {
                choose
                    .update(cx, |this, cx| {
                        this.opened = opened;
                        cx.notify();
                    })
                    .ok();
            },
        );
        let tools = div()
            .h_row()
            .gap(px(space::S12))
            .child(
                div()
                    .flex_none()
                    .w(px(metrics::GALLERY_SEARCH_W))
                    .child(field(
                        &self.query,
                        s::FIND_PROJECT,
                        Some(IconName::Search),
                        window,
                        cx,
                    )),
            )
            .child(
                filter
                    .id("opened-filter")
                    .role(Role::RadioGroup)
                    .aria_label(s::OPENED),
            );
        // Cột đều nhau, thẻ cuối hàng không giãn ra
        let gap = space::S16;
        let columns = ((width + gap) / (metrics::PROJECT_CARD_MIN + gap))
            .floor()
            .max(1.0);
        let card = ((width - gap * (columns - 1.0)) / columns).floor();
        let empty = shown.is_empty().then(|| {
            div()
                .h_row()
                .gap(px(space::S8))
                .py(px(space::S24))
                .text_color(t.text_secondary)
                .child(s::NO_PROJECT_FOUND)
                .child(link(
                    "show-all-projects",
                    s::SHOW_ALL_PROJECTS,
                    cx,
                    cx.listener(|this, _, window, cx| {
                        this.opened = Opened::Any;
                        (this.query).update(cx, |query, cx| query.set_value("", window, cx));
                        cx.notify();
                    }),
                ))
        });
        let cards = shown
            .iter()
            .enumerate()
            .map(|(i, project)| self.card(i, project, card, cx));
        div()
            .v_stack()
            .gap(px(space::S20))
            .w(px(width))
            .child(title)
            .children(self.setup_left(cx))
            .when(all >= metrics::GALLERY_FILTER_FROM, |d| d.child(tools))
            .child(div().flex().flex_wrap().gap(px(gap)).children(cards))
            .children(empty)
    }

    /// Các bước cài đặt còn thiếu, tới khi người dùng ẩn đi.
    fn setup_left(&self, cx: &Context<Self>) -> Option<Div> {
        if self.models.prefs.read(cx).settings.setup_hidden {
            return None;
        }
        let steps = setup::left(&self.models, cx)?;
        let hide = IconButton::new("hide-setup", IconName::X, s::SETUP_HIDE)
            .small()
            .on_click(cx.listener(|this, _, _, cx| {
                (this.models.prefs).update(cx, |prefs, cx| {
                    prefs.update_settings(cx, |s| s.setup_hidden = true)
                })
            }));
        let head = div()
            .h_row()
            .justify_between()
            .child(div().semibold().child(s::SETUP_LEFT))
            .child(hide);
        Some(div().v_stack().gap(px(space::S6)).child(head).child(steps))
    }

    fn card(
        &self,
        index: usize,
        project: &ProjectSummary,
        width: f32,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme(cx);
        let id = project.id;
        let missing = project.folder_missing;
        let now = self.models.service.now();
        let (edge, ring) = (t.border_control, t.focus_ring());
        let more = IconButton::new(
            ("card-more", id.0 as usize),
            IconName::Ellipsis,
            s::row_actions(&project.name),
        )
        .small()
        .no_tip()
        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
            this.menu(id, event.position(), cx);
        }));
        let opened = if missing {
            link(
                ("card-locate", id.0 as usize),
                s::FIND_AGAIN,
                cx,
                cx.listener(|this, _, window, cx| {
                    this.models.dispatch(OpenProjectFolder, window, cx)
                }),
            )
            .into_any_element()
        } else {
            div()
                .flex_none()
                .child(s::project_sub(project, false, &now))
                .into_any_element()
        };
        let books = if missing {
            div().text_color(t.warning).child(s::FOLDER_MISSING)
        } else {
            div().child(s::shelf(project.pdf_count, project.note_count))
        };
        let read = percent(project.read_pages, project.total_pages);
        let part = project.read_pages as f32 / project.total_pages.max(1) as f32;
        let body = div()
            .relative()
            .children(wood(Wood::Board, cx))
            .v_stack()
            .gap(px(space::S6))
            .pt(px(space::S8))
            .pb(px(space::S12))
            .pl(px(space::S16))
            .pr(px(space::S8))
            .child(
                div()
                    .h_row()
                    .gap(px(space::S8))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text(text::DIALOG_TITLE)
                            .child(project.name.clone()),
                    )
                    .child(more),
            )
            .child(
                div()
                    .h_row()
                    .gap(px(space::S8))
                    .pr(px(space::S8))
                    .child(div().flex_1().child(progress(part, cx)))
                    .child(
                        div()
                            .flex_none()
                            .text(text::SMALL)
                            .tabular()
                            .text_color(t.text_secondary)
                            .child(format!("{read}%")),
                    ),
            )
            .child(
                div()
                    .h_row()
                    .justify_between()
                    .gap(px(space::S8))
                    .pr(px(space::S8))
                    .text(text::LABEL)
                    .text_color(t.text_secondary)
                    .child(books.min_w_0().truncate())
                    .child(opened),
            );
        div()
            .id(("project-card", id.0 as usize))
            .test_support()
            .role(Role::Button)
            .aria_label(s::project_card(project, &now))
            .tab_index(0)
            .when(index == 0, |d| d.track_focus(&self.first))
            .v_stack()
            .w(px(width))
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(t.border_subtle)
            .bg(t.bg_raised)
            .shadow(resting(cx))
            .overflow_hidden()
            .hover(move |d| d.border_color(edge))
            .focus_visible(move |d| d.shadow(ring))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.menu(id, event.position, cx)
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if missing {
                    this.models.dispatch(OpenProjectFolder, window, cx);
                } else {
                    this.models.dispatch(OpenProject(id), window, cx);
                }
            }))
            .child(self.shelf(project, width, cx))
            .child(body)
    }

    fn menu(&self, id: ProjectId, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        self.models
            .menus
            .update(cx, |menus, cx| menus.open(project_actions(id), at, cx));
    }

    /// Mấy cuốn đầu đứng trên mặt kệ.
    fn shelf(&self, project: &ProjectSummary, width: f32, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let gap = space::S12;
        let room = width - 2.0 * space::S16;
        let fits = ((room + gap) / (metrics::COVER_W + gap)).floor() as usize;
        let shown = fits.min(project.books.len());
        let rest = project.pdf_count.saturating_sub(shown);
        let covers = project
            .books
            .iter()
            .take(shown)
            .map(|book| self.cover(book, cx));
        let count = (rest > 0 && shown > 0).then(|| {
            div()
                .absolute()
                .top(px(space::S8))
                .right(px(space::S8))
                .px(px(space::S6))
                .rounded(px(radius::ROW))
                .bg(t.bg_raised)
                .text(text::SMALL)
                .text_color(t.text_secondary)
                .child(s::more_books(rest))
        });
        let row = div()
            .flex()
            .size_full()
            .items_end()
            .gap(px(gap))
            .px(px(space::S16))
            .children(covers)
            .when(project.pdf_count == 0, |d| {
                d.items_center()
                    .justify_center()
                    .text(text::LABEL)
                    .text_color(t.text_tertiary)
                    .child(s::NO_PDF_YET)
            });
        div()
            .relative()
            .flex_none()
            .v_stack()
            .h(px(metrics::SHELF_H))
            .bg(t.bg_sunken)
            .children(wood(Wood::Desk, cx))
            .when(project.folder_missing, |d| d.opacity(metrics::DISABLED))
            .child(div().flex_1().min_h_0().child(row))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .h(px(if t.wood {
                        metrics::WOOD_SHELF_EDGE
                    } else {
                        metrics::SHELF_EDGE
                    }))
                    .bg(t.border_subtle)
                    .children(wood(Wood::Strip, cx)),
            )
            .children(count)
    }

    fn cover(&self, book: &Book, cx: &App) -> Div {
        let t = theme(cx);
        let frame = |width: f32, height: f32| {
            div()
                .flex_none()
                .w(px(width))
                .h(px(height))
                .rounded_t(px(metrics::COVER_RADIUS))
                .shadow(standing(cx))
                .overflow_hidden()
                .border_1()
                .border_color(t.border_subtle)
        };
        let drawn = self.covers.get(&book.id).filter(|c| c.link == book.link);
        if let Some(image) = drawn.and_then(|c| c.image.clone()) {
            let real = image.size(0);
            let (w, h) = (real.width.0 as f32, real.height.0 as f32);
            // Đúng tỉ lệ của trang: slide nằm ngang thì thấp hơn cuốn sách
            let zoom = (metrics::COVER_W / w).min(metrics::COVER_H / h);
            return frame(w * zoom, h * zoom).child(
                img(image)
                    .size_full()
                    .object_fit(ObjectFit::Fill)
                    .rounded_t(px(metrics::COVER_RADIUS)),
            );
        }
        let (paper, ink) = if t.wood {
            (tokens::paper::soft_bg(), tokens::paper::soft_text())
        } else if t.shown == ThemeMode::MonoDark {
            // Giấy tối của PDF hơi ánh xanh
            (t.bg_raised, t.text_primary)
        } else if t.dark {
            (tokens::paper::dark_bg(), tokens::paper::dark_text())
        } else {
            (t.paper, t.paper_text)
        };
        frame(metrics::COVER_W, metrics::COVER_H)
            .flex()
            .bg(paper)
            .child(
                div()
                    .flex_none()
                    .w(px(metrics::COVER_SPINE))
                    .h_full()
                    .bg(t.kind_pdf),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .p(px(space::S8))
                    .text(text::SMALL)
                    .medium()
                    .text_color(ink)
                    .line_clamp(metrics::COVER_LINES)
                    .child(book.title.clone()),
            )
    }
}

impl Render for Start {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let room = f32::from(window.viewport_size().width) - 2.0 * metrics::GALLERY_PAD;
        let new = self.models.library.read(cx).projects.is_empty();
        let page = if new {
            self.first_run(cx)
        } else {
            self.gallery(room.min(metrics::GALLERY_W), window, cx)
        };
        // Lần đầu đã có sẵn khung thả trong trang
        let drop = (!new && self.dragged(cx).is_some()).then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.bg_surface.opacity(metrics::DROP_VEIL))
                .child(self.drop_zone(cx).w(relative(0.5)))
        });
        div()
            .relative()
            .size_full()
            .bg(t.bg_surface)
            .children(wood(Wood::Desk, cx))
            .text(text::UI)
            .child(
                div()
                    .id("start")
                    .test_support()
                    .size_full()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .px(px(metrics::GALLERY_PAD))
                            .py(px(metrics::HOME_TOP))
                            .child(page),
                    ),
            )
            .children(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::{DAY_MS, Opened};

    #[test]
    fn the_filter_splits_by_age() {
        let now = 100 * DAY_MS;
        let kept = |days: i64| {
            let at = Some(now - days * DAY_MS);
            [Opened::Any, Opened::Week, Opened::Month, Opened::Older].map(|o| o.keeps(at, now))
        };
        assert_eq!(kept(0), [true, true, true, false]);
        assert_eq!(kept(7), [true, false, true, false]);
        assert_eq!(kept(30), [true, false, false, true]);
        let never = [Opened::Any, Opened::Week, Opened::Month, Opened::Older];
        assert_eq!(
            never.map(|o| o.keeps(None, now)),
            [true, false, false, true]
        );
    }
}
