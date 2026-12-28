//! Lớp kéo thả phủ cả cửa sổ. Lúc kéo chỉ view này vẽ lại; khung bên dưới lấy từ bộ nhớ đệm.

use crate::model::Models;
use crate::model::drag::{Drop, Source};
use crate::model::library::Group;
use crate::model::tree::{Section, Spot};
use crate::service::Entry;
use crate::strings as s;
use crate::theme::tokens::{motion, radius, size, space, text};
use crate::theme::tween::Tween;
use crate::theme::{IconName, StyledExt, metrics, still, theme};
use crate::ui::icon::pdf_icon;
use crate::ui::{icon, kind_icon};
use gpui::{
    AnyElement, App, Bounds, Context, DragMoveEvent, ExternalPaths, Hsla, InteractiveElement,
    IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render,
    SharedString, Styled, Task, Window, canvas, div, prelude::FluentBuilder, px,
};
use std::path::Path;
use std::time::{Duration, Instant};
use zbook_core::FolderId;
use zbook_core::workspace::{Side, TabKind};

pub struct DragLayer {
    models: Models,
    at: Point<Pixels>,
    pub drop: Option<Drop>,
    zone: Option<Tween<Bounds<Pixels>>>,
    /// Thư mục đang gập ở dưới con trỏ, sắp tự mở ra.
    opening: Option<(FolderId, Task<()>)>,
    /// Lần cuộn gần nhất, khi con trỏ đang ở sát mép của ghi chú hoặc của danh sách trong sidebar.
    rolled: Option<Instant>,
    /// Đã hẹn cuộn tiếp ở khung hình sau.
    waiting: bool,
}

impl DragLayer {
    pub fn new(models: Models, cx: &mut Context<Self>) -> Self {
        models.geometry.borrow_mut().layer = Some(cx.entity_id());
        cx.observe(&models.drag, |this, drag, cx| {
            if drag.read(cx).active.is_none() {
                this.drop = None;
                this.zone = None;
                this.opening = None;
                this.rolled = None;
                this.models.geometry.borrow_mut().note = None;
            }
            cx.notify();
        })
        .detach();
        Self {
            models,
            at: Point::default(),
            drop: None,
            zone: None,
            opening: None,
            rolled: None,
            waiting: false,
        }
    }

    /// Cả app chỉ còn đúng tab đang kéo.
    fn alone(&self, source: &Source, cx: &App) -> bool {
        let layout = self.models.layout.read(cx);
        let [pane] = layout.panes() else {
            return false;
        };
        matches!(&pane.tabs[..], [tab] if Some(tab.kind) == source.kind())
    }

    fn aim(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.at = at;
        self.retarget(cx);
        self.hover_folder(cx);
        cx.notify();
    }

    /// Dừng trên một thư mục đang gập thì nó mở ra, để thả được vào sâu hơn.
    fn hover_folder(&mut self, cx: &mut Context<Self>) {
        let into = matches!(
            self.drop,
            Some(Drop::Place(Spot::Into(Some(_))) | Drop::Add(Some(_)))
        );
        let folder = (self.models.geometry.borrow())
            .closed_folder_at(self.at)
            .filter(|_| into);
        if folder == self.opening.as_ref().map(|(id, _)| *id) {
            return;
        }
        self.opening = folder.map(|id| {
            let wait = Duration::from_millis(metrics::HOVER_OPEN_MS);
            let timer = cx.background_executor().timer(wait);
            let task = cx.spawn(async move |this, cx| {
                timer.await;
                this.update(cx, |this, cx| {
                    this.models
                        .layout
                        .update(cx, |layout, cx| layout.open_folder(id, true, cx));
                })
                .ok();
            });
            (id, task)
        });
    }

    /// Tính lại đích từ vị trí con trỏ.
    fn retarget(&mut self, cx: &App) {
        let at = self.at;
        let drag = self.models.drag.read(cx);
        let Some(active) = &drag.active else { return };
        let mut geometry = self.models.geometry.borrow_mut();
        // Ghi chú vừa bị tab khác che thì không vẽ nữa, nên cũng không tự gỡ các khe của nó
        let layout = self.models.layout.read(cx);
        let shown = |note| {
            let open = (0..layout.panes().len()).filter_map(|pane| layout.active_in(pane));
            !geometry.home && open.into_iter().any(|tab| tab.kind == TabKind::Note(note))
        };
        if geometry.note.as_ref().is_some_and(|area| !shown(area.note)) {
            geometry.note = None;
        }
        let drop = geometry.drop_at(at, &active.source, self.alone(&active.source, cx));
        // Chỗ thả không đổi gì, hoặc thư mục không vào được chính nó: coi như không có đích
        let library = self.models.library.read(cx);
        let drop = drop.filter(|drop| match (drop, &active.source) {
            (Drop::Place(spot), Source::Rows(rows)) => !library.plan(rows, *spot).is_empty(),
            _ => true,
        });
        let area = drop.and_then(|d| geometry.zone(d));
        std::mem::drop(geometry);
        if drop != self.drop {
            let now = cx.background_executor().now();
            self.zone = match (area, &self.zone) {
                (None, _) => None,
                (Some(to), Some(old)) if !still(cx) => {
                    Some(Tween::new(old.value(now), to, motion::BASE, now))
                }
                (Some(to), _) => Some(Tween::new(to, to, motion::BASE, now)),
            };
            self.drop = drop;
        }
    }

    /// Con trỏ sát mép trên hoặc dưới của ghi chú, hoặc của một danh sách trong sidebar: cuộn ở từng khung hình, tới khi rời ra, hết chỗ hoặc thả.
    fn roll(&mut self, window: &Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let last = self.rolled.take();
        let rolled = {
            let mut geometry = self.models.geometry.borrow_mut();
            let by = |speed: f32| last.map(|last| px(speed * (now - last).as_secs_f32()));
            if let Some(area) = &mut geometry.note {
                let speed = area.pull(self.at);
                if speed == 0.0 {
                    return;
                }
                by(speed).map(|by| (area.roll(by), area.view))
            } else {
                let Some((list, speed)) = geometry.list_pull(self.at) else {
                    return;
                };
                let Some(view) = geometry.side_view else {
                    return;
                };
                by(speed).map(|by| (geometry.roll_list(list, by), view))
            }
        };
        match rolled {
            Some((false, _)) if last != Some(now) => return,
            Some((true, view)) => {
                App::notify(cx, view);
                self.aim(self.at, cx);
            }
            _ => {}
        }
        self.rolled = Some(now);
        if std::mem::replace(&mut self.waiting, true) {
            return;
        }
        let this = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            this.update(cx, |this, cx| {
                this.waiting = false;
                this.roll(window, cx);
            })
            .ok();
        });
    }

    fn moved(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        let held = event.pressed_button == Some(MouseButton::Left);
        let dragging = self
            .models
            .drag
            .update(cx, |drag, cx| drag.moved(event.position, held, cx));
        if dragging {
            self.aim(event.position, cx);
            self.roll(window, cx);
        }
    }

    /// `true` khi vừa kết thúc một lần kéo: không để hàng bên dưới nhận thành một cú bấm.
    fn released(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) -> bool {
        let dragging = self.models.drag.read(cx).active.is_some();
        if dragging {
            self.aim(event.position, cx);
        }
        let drop = self.drop;
        self.models
            .drag
            .update(cx, |drag, cx| drag.finish(drop, cx));
        dragging
    }

    fn files(&mut self, paths: &ExternalPaths, at: Point<Pixels>, cx: &mut Context<Self>) {
        let paths = paths.paths().to_vec();
        let label = paths
            .first()
            .and_then(|p| p.file_stem())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.models
            .drag
            .update(cx, |drag, cx| drag.files(paths, label.into(), cx));
        self.aim(at, cx);
    }

    fn zone(&self, now: Instant, cx: &App) -> Option<AnyElement> {
        let t = theme(cx);
        let area = self.zone.as_ref()?.value(now);
        let drop = self.drop?;
        let (label, name) = match drop {
            Drop::Edge(Side::Left) => (s::DROP_OPEN_LEFT, IconName::Columns2),
            Drop::Edge(Side::Right) => (s::DROP_OPEN_RIGHT, IconName::Columns2),
            _ => (s::DROP_OPEN_HERE, IconName::BookOpen),
        };
        let active = self.models.drag.read(cx).active.as_ref()?;
        let project = &self.models.library.read(cx).current;
        let (label, name): (SharedString, _) = match (&active.source, project) {
            (Source::Files(_), Some(project)) => (
                s::drop_add_open(&project.summary.name, label).into(),
                IconName::FilePlus,
            ),
            _ => (label.into(), name),
        };
        Some(
            div()
                .absolute()
                .left(area.left())
                .top(area.top())
                .w(area.size.width)
                .h(area.size.height)
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::ROW))
                .bg(t.accent_soft)
                .border_2()
                .border_color(t.accent)
                .child(
                    div()
                        .h_row()
                        .flex_none()
                        .gap(px(space::S6))
                        .h(px(size::BUTTON))
                        .px(px(space::S12))
                        .rounded(px(radius::CONTROL))
                        .bg(t.accent)
                        .text(text::UI)
                        .medium()
                        .text_color(t.accent_on)
                        .child(icon(name, size::ICON, t.accent_on))
                        .child(label),
                )
                .into_any_element(),
        )
    }

    /// Vạch chèn giữa hai hàng hoặc hai tab; khung quanh sidebar khi thả file để thêm.
    fn marker(&self, cx: &App) -> Option<AnyElement> {
        let t = theme(cx);
        let geometry = self.models.geometry.borrow();
        let dot = metrics::INSERT_DOT;
        let line = |(at, width): (Point<Pixels>, Pixels), behind: Hsla| {
            div()
                .absolute()
                .left(at.x)
                .top(at.y - px(dot / 2.0))
                .w(width)
                .h(px(dot))
                .child(
                    div()
                        .absolute()
                        .left(px(space::S4))
                        .right(px(space::S4))
                        .top(px((dot - metrics::INSERT_LINE) / 2.0))
                        .h(px(metrics::INSERT_LINE))
                        .rounded(px(metrics::INSERT_LINE / 2.0))
                        .bg(t.accent),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .size(px(dot))
                        .rounded(px(dot / 2.0))
                        .bg(behind)
                        .border_2()
                        .border_color(t.accent),
                )
                .into_any_element()
        };
        let frame = |area: Bounds<Pixels>| {
            div()
                .absolute()
                .left(area.left() + px(space::S4))
                .top(area.top())
                .w(area.size.width - px(space::S8))
                .h(area.size.height)
                .rounded(px(radius::CONTROL))
                .bg(t.accent_soft)
                .border_2()
                .border_color(t.accent)
                .into_any_element()
        };
        match self.drop? {
            Drop::Place(Spot::Beside { row, after }) => {
                Some(line(geometry.insert_line(row, after)?, t.bg_chrome))
            }
            Drop::Place(Spot::Into(Some(folder))) | Drop::Add(Some(folder)) => {
                Some(frame(geometry.folder_block(folder)?))
            }
            Drop::Place(Spot::Into(None)) => {
                let active = self.models.drag.read(cx).active.as_ref()?;
                let section = match &active.source {
                    Source::Rows(rows) => match rows.first()? {
                        Entry::Folder(_) => Section::Tree,
                        Entry::Item(item) => Section::Loose(Group::of(*item)),
                    },
                    _ => return None,
                };
                Some(frame(geometry.section_block(section)?))
            }
            Drop::Group => Some(frame(geometry.section_block(Section::Tree)?)),
            // Khe không có chỗ cho chấm rỗng như ở sidebar
            Drop::Quote { at, .. } => Some(line(geometry.quote_line(at)?, t.accent)),
            Drop::Strip { pane, index } => {
                let at = geometry.tab_line(pane, index)?;
                Some(
                    div()
                        .absolute()
                        .left(at.x - px(metrics::INSERT_LINE / 2.0))
                        .top(at.y)
                        .w(px(metrics::INSERT_LINE))
                        .h(px(size::TABS))
                        .bg(t.accent)
                        .into_any_element(),
                )
            }
            // Nơi file sẽ hiện ra
            Drop::Add(None) => {
                let pdfs = Section::Loose(Group::Pdf);
                Some(frame(geometry.section_block(pdfs)?))
            }
            _ => None,
        }
    }

    /// Nói trước việc sẽ xảy ra khi thả vào sidebar.
    fn tip(&self, count: usize, cx: &App) -> Option<String> {
        let library = self.models.library.read(cx);
        let folder = |id| library.folder(id).map(|f| f.name.clone());
        match self.drop? {
            Drop::Add(None) => {
                let project = &library.current.as_ref()?.summary;
                Some(s::drop_add(count, &project.name))
            }
            Drop::Add(Some(id)) => Some(s::drop_add(count, &folder(id)?)),
            Drop::Place(Spot::Into(Some(id))) => Some(s::into_folder(&folder(id)?)),
            Drop::Place(Spot::Into(None)) => Some(s::OUT_OF_FOLDERS.to_owned()),
            Drop::Group => Some(s::INTO_NEW_FOLDER.to_owned()),
            _ => None,
        }
    }

    fn ghost(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let t = theme(cx);
        let active = self.models.drag.read(cx).active.as_ref()?;
        let view = window.viewport_size();
        let (widest, page) = match &active.source {
            Source::Passage { span, .. } => (metrics::GHOST_QUOTE_MAX, Some(span.0.page)),
            _ => (metrics::GHOST_MAX, None),
        };
        let left = (self.at.x + px(metrics::GHOST_DX)).min(view.width - px(widest));
        let top = (self.at.y + px(metrics::GHOST_DY)).min(view.height - px(size::INPUT));
        let card = || {
            div()
                .absolute()
                .h(px(size::INPUT))
                .rounded(px(radius::CONTROL))
                .bg(t.bg_raised)
                .shadow(t.drag_shadow())
        };
        let files = match &active.source {
            Source::Files(paths) => Some(paths.iter().filter(|p| is_pdf(p)).count().max(1)),
            Source::Rows(rows) if rows.len() > 1 => Some(rows.len()),
            _ => None,
        };
        let lead = match (&active.source, active.source.kind()) {
            (Source::Passage { .. }, _) => icon(IconName::Quote, size::ICON, t.kind_pdf),
            (Source::Rows(rows), _) => match rows.first()? {
                Entry::Folder(_) => icon(IconName::Folder, size::ICON, t.text_secondary),
                Entry::Item(item) => kind_icon(*item, size::ICON, cx),
            },
            (_, Some(kind)) => kind_icon(kind, size::ICON, cx),
            (_, None) => pdf_icon(size::ICON, cx),
        };
        let front = card()
            .left(left)
            .top(top)
            .h_row()
            .gap(px(space::S8))
            .pl(px(space::S8 + space::S2))
            .pr(px(space::S12))
            .max_w(px(widest))
            .text(text::UI)
            // Tên file thì đậm, chữ trích thì không
            .when(page.is_none(), |d| d.medium())
            .child(lead)
            .child(div().min_w_0().truncate().child(active.label.clone()))
            .children(page.map(|page| {
                div()
                    .flex_none()
                    .text(text::LABEL)
                    .text_color(t.text_tertiary)
                    .child(s::page(page.0 + 1))
            }))
            .children(files.map(|n| {
                div()
                    .h_row()
                    .flex_none()
                    .justify_center()
                    .min_w(px(space::S20))
                    .h(px(space::S16 + space::S2))
                    .px(px(metrics::GAP_TIGHT))
                    .rounded(px((space::S16 + space::S2) / 2.0))
                    .bg(t.accent)
                    .text(text::SMALL)
                    .semibold()
                    .text_color(t.accent_on)
                    .child(n.to_string())
            }));
        let tip = self.tip(files.unwrap_or(1), cx).map(|tip| {
            div()
                .absolute()
                .left(left)
                .top(top + px(size::INPUT + space::S8))
                .h_row()
                .h(px(size::BUTTON - space::S2))
                .max_w(px(widest))
                .px(px(space::S8))
                .rounded(px(radius::CONTROL))
                .bg(t.accent)
                .text(text::LABEL)
                .medium()
                .text_color(t.accent_on)
                .child(div().min_w_0().truncate().child(tip))
        });
        Some(
            div()
                .absolute()
                .inset_0()
                .children(files.filter(|n| *n > 1).map(|_| {
                    card()
                        .left(left + px(space::S6))
                        .top(top + px(space::S6))
                        .w(px(metrics::GHOST_MAX - space::S24))
                        .opacity(0.7)
                }))
                .child(front)
                .children(tip)
                .into_any_element(),
        )
    }
}

pub fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

impl Render for DragLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        if self.zone.as_ref().is_some_and(|z| !z.done(now)) {
            window.request_animation_frame();
        }
        let drag = self.models.drag.read(cx);
        let dragging = drag.active.is_some();
        if dragging
            && !matches!(
                drag.active.as_ref().map(|a| &a.source),
                Some(Source::Tab { .. })
            )
        {
            // Ghi chú hoặc danh sách có thể vừa cuộn hay vừa đổi dưới con trỏ đứng yên
            self.retarget(cx);
        }
        let view = cx.entity();
        let listen = canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let moved = view.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }
                    let models = &moved.read(cx).models;
                    let drag = models.drag.read(cx);
                    let files = drag
                        .active
                        .as_ref()
                        .is_some_and(|a| matches!(a.source, Source::Files(_)));
                    // File từ hệ điều hành đi theo `on_drag_move`, không có nút chuột
                    if !files && (drag.is_pressed() || drag.active.is_some()) {
                        moved.update(cx, |this, cx| this.moved(event, window, cx));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture()
                        && event.button == MouseButton::Left
                        && view.update(cx, |this, cx| this.released(event, cx))
                    {
                        cx.stop_propagation();
                    }
                });
            },
        );
        div()
            .absolute()
            .inset_0()
            .font_family(crate::theme::tokens::font::UI)
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let paths = event.drag(cx).clone();
                    this.files(&paths, event.event.position, cx);
                }),
            )
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.files(paths, window.mouse_position(), cx);
                let drop = this.drop;
                this.models
                    .drag
                    .update(cx, |drag, cx| drag.finish(drop, cx));
            }))
            .on_file_drop_exit(cx.listener(|this, _, _, cx| {
                this.models.drag.update(cx, |drag, cx| drag.cancel(cx));
            }))
            .child(listen.size_full())
            .when(dragging, |d| {
                d.block_mouse_except_scroll()
                    .children(self.zone(now, cx))
                    .children(self.marker(cx))
                    .children(self.ghost(window, cx))
            })
    }
}
