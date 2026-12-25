use crate::actions::*;
use crate::model::Models;
use crate::service::{ProjectSummary, percent};
use crate::strings as s;
use crate::theme::tokens::{size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::{
    MenuEntry, MenuItem, float, menu_action, menu_len, menu_line, menu_list, menu_row,
};
use crate::ui::{IconButton, icon, link};
use gpui::{
    Action, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, Window,
    accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use zbook_core::ProjectId;

/// Menu ở nút project: đổi, tạo, mở lại, và thao tác với từng project.
pub struct ProjectMenu {
    models: Models,
    selected: usize,
    /// Menu con của một project, và dòng đang chọn trong đó.
    actions: Option<(ProjectId, Option<usize>)>,
    focus: FocusHandle,
}

/// Việc làm được với một project, ở menu này và ở trang chủ.
pub fn project_actions(id: ProjectId) -> Vec<MenuEntry> {
    vec![
        MenuItem::new(IconName::PenLine, s::RENAME, RenameProject(id))
            .key(keys::RENAME)
            .into(),
        MenuItem::new(IconName::Folder, s::REVEAL, RevealProject(id)).into(),
        MenuEntry::Line,
        MenuItem::new(IconName::X, s::REMOVE_FROM_ZBOOK, RemoveProject(id)).into(),
    ]
}

impl EventEmitter<DismissEvent> for ProjectMenu {}

impl Focusable for ProjectMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ProjectMenu {
    pub fn new(models: Models, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.library, |_, _, cx| cx.notify()).detach();
        Self {
            models,
            selected: 0,
            actions: None,
            focus: cx.focus_handle(),
        }
    }

    /// Mấy project mở gần nhất. Cả danh sách nằm ở trang chủ.
    fn projects(&self, cx: &App) -> Vec<ProjectSummary> {
        let recent = self.models.library.read(cx).recent();
        let few = recent.into_iter().take(metrics::PROJECTS_IN_MENU);
        few.cloned().collect()
    }

    fn footer(&self, cx: &App) -> Vec<MenuEntry> {
        let mut entries = Vec::new();
        let library = self.models.library.read(cx);
        let all = library.projects.len();
        if all > metrics::PROJECTS_IN_MENU && library.current.is_some() {
            entries.push(MenuItem::new(IconName::House, s::all_projects(all), OpenLibrary).into());
            entries.push(MenuEntry::Line);
        }
        if let Some(p) = &library.current {
            let overview = s::overview_of(&p.summary.name);
            entries.push(MenuItem::new(IconName::BookOpen, overview, GoHome).into());
        }
        entries.push(MenuItem::new(IconName::Plus, s::CREATE_PROJECT, CreateProject).into());
        entries.push(MenuItem::new(IconName::FolderOpen, s::OPEN_FOLDER, OpenProjectFolder).into());
        entries
    }

    fn send(&mut self, action: Box<dyn Action>, window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
        let root = self.models.root.clone();
        window.defer(cx, move |window, cx| {
            root.dispatch_action(&*action, window, cx)
        });
    }

    fn open(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let action: Option<Box<dyn Action>> = match self.projects(cx).get(index) {
            Some(p) if p.folder_missing => Some(Box::new(OpenProjectFolder)),
            Some(p) => Some(Box::new(OpenProject(p.id))),
            None => menu_action(&self.footer(cx), index - self.projects(cx).len()),
        };
        if let Some(action) = action {
            self.send(action, window, cx);
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let (selected, len) = match &self.actions {
            Some((id, on)) => (
                on.map_or(if by > 0 { -1 } else { 0 }, |i| i as isize),
                menu_len(&project_actions(*id)),
            ),
            None => (
                self.selected as isize,
                self.projects(cx).len() + menu_len(&self.footer(cx)),
            ),
        };
        let next = (selected + by).rem_euclid(len.max(1) as isize) as usize;
        match &mut self.actions {
            Some((_, on)) => *on = Some(next),
            None => self.selected = next,
        }
        cx.notify();
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.actions {
            Some((id, Some(on))) => {
                if let Some(action) = menu_action(&project_actions(id), on) {
                    self.send(action, window, cx);
                }
            }
            Some(_) => {}
            None => self.open(self.selected, window, cx),
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.projects(cx).get(self.selected).map(|p| p.id);
        match event.keystroke.key.as_str() {
            "right" => self.actions = current.map(|id| (id, Some(0))),
            "left" => self.actions = None,
            "f2" => {
                if let Some(id) = current {
                    self.send(Box::new(RenameProject(id)), window, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn row(
        &self,
        index: usize,
        project: &ProjectSummary,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme(cx);
        let id = project.id;
        let current = self.models.library.read(cx).project_id() == Some(id);
        let on = self.selected == index || self.actions.is_some_and(|(p, _)| p == id);
        let missing = project.folder_missing;
        let now = self.models.service.now();
        let trailing = if on && !missing {
            IconButton::new(
                ("project-more", index),
                IconName::Ellipsis,
                s::row_actions(&project.name),
            )
            .small()
            .icon_size(size::ICON)
            .no_tip()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.actions = match this.actions {
                    Some((open, _)) if open == id => None,
                    _ => Some((id, None)),
                };
                cx.notify();
            }))
            .into_any_element()
        } else if missing {
            link(
                ("project-locate", index),
                s::FIND_AGAIN,
                cx,
                cx.listener(|this, _, window, cx| {
                    this.send(Box::new(OpenProjectFolder), window, cx)
                }),
            )
            .into_any_element()
        } else {
            div()
                .text(text::SMALL)
                .tabular()
                .text_color(t.text_tertiary)
                .when(project.total_pages > 0, |d| {
                    d.child(format!(
                        "{}%",
                        percent(project.read_pages, project.total_pages)
                    ))
                })
                .into_any_element()
        };
        menu_row(index, project.name.clone(), on, cx)
            .h(px(metrics::PROJECT_ROW))
            .gap(px(space::S8 + space::S2))
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over && (this.selected != index || this.actions.is_some()) {
                    this.selected = index;
                    this.actions = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.open(index, window, cx)))
            .child(div().flex_none().size(px(size::ICON)).when(current, |d| {
                d.child(icon(IconName::Check, size::ICON, t.accent))
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_stack()
                    .child(
                        div()
                            .truncate()
                            .when(current, |d| d.semibold())
                            .when(missing, |d| d.text_color(t.text_tertiary))
                            .child(project.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text(text::SMALL)
                            .text_color(if missing { t.warning } else { t.text_tertiary })
                            .child(s::project_sub(project, current, &now)),
                    ),
            )
            .child(trailing)
    }
}

impl Render for ProjectMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let projects = self.projects(cx);
        let count = projects.len();
        let rows: Vec<_> = projects
            .iter()
            .enumerate()
            .map(|(i, p)| self.row(i, p, cx).into_any_element())
            .collect();
        let view = cx.weak_entity();
        let footer = menu_list(
            &self.footer(cx),
            self.selected.checked_sub(count),
            cx,
            {
                let view = view.clone();
                move |index, _, cx| {
                    view.update(cx, |this, cx| {
                        if this.selected != count + index || this.actions.is_some() {
                            this.selected = count + index;
                            this.actions = None;
                            cx.notify();
                        }
                    })
                    .ok();
                }
            },
            {
                let view = view.clone();
                move |index, window, cx| {
                    view.update(cx, |this, cx| this.open(count + index, window, cx))
                        .ok();
                }
            },
        );
        let submenu = self.actions.and_then(|(id, on)| {
            let at = projects.iter().position(|p| p.id == id)?;
            let entries = project_actions(id);
            let hover = {
                let view = view.clone();
                move |index: usize, _: &mut Window, cx: &mut App| {
                    view.update(cx, |this, cx| {
                        if this.actions != Some((id, Some(index))) {
                            this.actions = Some((id, Some(index)));
                            cx.notify();
                        }
                    })
                    .ok();
                }
            };
            let choose = move |index: usize, window: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| {
                    this.actions = Some((id, Some(index)));
                    this.confirm(window, cx);
                })
                .ok();
            };
            Some(
                float(cx)
                    .occlude()
                    .absolute()
                    .left(px(metrics::PROJECT_MENU_W + space::S6))
                    .top(px(space::S4 + metrics::PROJECT_ROW * at as f32))
                    .w(px(metrics::PROJECT_SUBMENU_W))
                    .p(px(space::S4))
                    .children(menu_list(&entries, on, cx, hover, choose)),
            )
        });
        div()
            .track_focus(&self.focus)
            .key_context(LIST)
            .id("projects")
            .test_support()
            .role(Role::Menu)
            .aria_label(s::CHANGE_PROJECT)
            .relative()
            .text(text::UI)
            .on_key_down(cx.listener(Self::key))
            .on_action(cx.listener(|this, _: &ListUp, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &ListDown, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &ListConfirm, window, cx| this.confirm(window, cx)))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| {
                if this.actions.take().is_some() {
                    cx.notify();
                } else {
                    cx.emit(DismissEvent);
                }
            }))
            .child(
                float(cx)
                    .occlude()
                    .w(px(metrics::PROJECT_MENU_W))
                    .p(px(space::S4))
                    .children(rows)
                    .when(count > 0, |d| d.child(menu_line(cx)))
                    .children(footer),
            )
            .children(submenu)
    }
}
