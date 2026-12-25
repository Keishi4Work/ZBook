use crate::actions::{Cancel, LIST, ListConfirm, MarkPages, keys};
use crate::model::Models;
use crate::service::{
    BookClear, ImportPreview, Mark, NewProject, NoteFolder, PageMark, PdfItem, ProjectSummary,
};
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::icon::pdf_icon;
use crate::ui::menu::float;
use crate::ui::{Button, field, icon, segmented};
use gpui::{
    AnyElement, App, AppContext, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, ParentElement, PathPromptOptions, Render,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Task, Window, accesskit::Role, div,
    prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use gpui_kit::base::ObservedElement;
use gpui_kit::component::input::{InputEvent, InputState};
use std::ops::Range;
use std::path::PathBuf;
use zbook_core::{DocId, ProjectId};

/// Số file hiện tên trong hộp tạo project; còn lại gộp thành một dòng.
const LISTED: usize = 3;

pub enum Confirmed {
    Create(NewProject),
    Rename(ProjectId, String),
    Remove(ProjectId),
    /// Thoát dù còn chữ chưa lưu.
    Quit,
    /// Xóa phần đã chọn trong dữ liệu của một PDF.
    Clear(DocId, BookClear),
}

/// Khung chung của hộp thoại: tiêu đề, thân, hàng nút.
pub(super) fn frame(title: SharedString, width: f32, cx: &App) -> ObservedElement<Stateful<Div>> {
    float(cx)
        .id("dialog")
        .test_support()
        .role(Role::Dialog)
        .aria_label(title.clone())
        .occlude()
        .key_context(LIST)
        .v_stack()
        .gap(px(space::S12))
        .w(px(width))
        .p(px(space::S20))
        .rounded(px(radius::DIALOG))
        .text(text::UI)
        .child(div().text(text::DIALOG_TITLE).child(title))
}

pub(super) fn buttons() -> Div {
    div()
        .flex()
        .justify_end()
        .gap(px(space::S8))
        .mt(px(space::S8))
}

fn labelled(label: &'static str) -> Div {
    div()
        .v_stack()
        .gap(px(space::S6))
        .child(div().text(text::LABEL).medium().child(label))
}

enum Job {
    Create(ImportPreview),
    Rename(ProjectId),
}

/// Tạo project, hoặc đổi tên một project.
pub struct NameDialog {
    models: Models,
    task: Job,
    pub input: Entity<InputState>,
    folder: Option<NoteFolder>,
    /// Thư mục người dùng tự chọn; đổi tên project thì không đổi theo.
    chosen: Option<PathBuf>,
    lookup: Option<Task<()>>,
    pub busy: bool,
    pub error: Option<SharedString>,
}

impl EventEmitter<DismissEvent> for NameDialog {}
impl EventEmitter<Confirmed> for NameDialog {}

impl Focusable for NameDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl NameDialog {
    pub fn create(
        models: Models,
        preview: ImportPreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = preview.suggested_name.clone().unwrap_or_default();
        Self::build(models, Job::Create(preview), name, window, cx)
    }

    pub fn rename(
        models: Models,
        project: &ProjectSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = project.name.clone();
        Self::build(models, Job::Rename(project.id), name, window, cx)
    }

    fn build(
        models: Models,
        task: Job,
        name: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        input.update(cx, |input, cx| input.select_all(window, cx));
        cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::Change => this.look_up(cx),
            InputEvent::PressEnter { .. } => this.confirm(cx),
            _ => cx.notify(),
        })
        .detach();
        let mut this = Self {
            models,
            task,
            input,
            folder: None,
            chosen: None,
            lookup: None,
            busy: false,
            error: None,
        };
        this.look_up(cx);
        this
    }

    fn name(&self, cx: &App) -> String {
        self.input.read(cx).value().trim().to_owned()
    }

    /// Xem thư mục ghi chú tương ứng và số ghi chú đã có sẵn trong đó.
    fn look_up(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        cx.notify();
        if !matches!(self.task, Job::Create(_)) {
            return;
        }
        let name = self.name(cx);
        if name.is_empty() && self.chosen.is_none() {
            self.folder = None;
            return;
        }
        let task = self
            .models
            .service
            .note_folder(&name, self.chosen.clone(), cx);
        self.lookup = Some(cx.spawn(async move |this, cx| {
            let folder = task.await;
            this.update(cx, |this, cx| {
                match folder {
                    Ok(folder) => this.folder = Some(folder),
                    Err(error) => this.error = Some(error.to_string().into()),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(s::NOTE_FOLDER.into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = picked.await
                && let Some(path) = paths.pop()
            {
                this.update(cx, |this, cx| {
                    this.chosen = Some(path);
                    this.look_up(cx);
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn confirm(&mut self, cx: &mut Context<Self>) {
        let name = self.name(cx);
        if self.busy || name.is_empty() || self.input.read(cx).is_composing() {
            return;
        }
        match &self.task {
            Job::Rename(id) => cx.emit(Confirmed::Rename(*id, name)),
            Job::Create(preview) => {
                // Chưa biết thư mục nào thì chưa tạo: không đoán chỗ ghi file của người dùng
                let Some(folder) = &self.folder else { return };
                cx.emit(Confirmed::Create(NewProject {
                    name,
                    folder: folder.path.clone(),
                    pdfs: preview.pdfs.iter().map(|p| p.path.clone()).collect(),
                }));
            }
        }
        self.busy = true;
        cx.notify();
    }

    fn folder_part(&self, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let folder = self.folder.as_ref();
        let notes = folder.map_or(0, |f| f.existing_notes);
        labelled(s::NOTE_FOLDER)
            .child(
                div()
                    .h_row()
                    .h(px(size::INPUT))
                    .gap(px(space::S8))
                    .child(icon(IconName::Folder, size::ICON, t.text_secondary))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(folder.map(|f| f.display.clone()).unwrap_or_default()),
                    )
                    .child(
                        Button::new("change-folder", s::CHANGE)
                            .ghost()
                            .color(t.accent)
                            .on_click(cx.listener(|this, _, _, cx| this.choose_folder(cx))),
                    ),
            )
            .when(notes > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .gap(px(space::S8))
                        .text(text::LABEL)
                        .text_color(t.text_secondary)
                        .child(icon(IconName::Info, metrics::ICON_SM, t.accent))
                        .child(div().flex_1().child(s::folder_has_notes(notes))),
                )
            })
    }

    fn files_part(preview: &ImportPreview, cx: &App) -> Div {
        let t = theme(cx);
        let line = || div().h_row().h(px(metrics::OMNI_H)).gap(px(space::S8));
        labelled(s::PDF)
            .child(
                div()
                    .v_stack()
                    .children(preview.pdfs.iter().take(LISTED).map(|file| {
                        line()
                            .child(pdf_icon(size::ICON, cx))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(file.title.clone()),
                            )
                            .children(file.page_count.map(|n| {
                                div()
                                    .flex_none()
                                    .text(text::SMALL)
                                    .tabular()
                                    .text_color(t.text_tertiary)
                                    .child(s::pages(n))
                            }))
                    }))
                    .when(preview.pdfs.len() > LISTED, |d| {
                        d.child(
                            line()
                                .pl(px(space::S24))
                                .text_color(t.text_secondary)
                                .child(s::more_files(preview.pdfs.len() - LISTED)),
                        )
                    }),
            )
            .child(
                div()
                    .text(text::LABEL)
                    .text_color(t.text_tertiary)
                    .child(s::FILES_STAY),
            )
    }
}

impl Render for NameDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let (title, primary) = match &self.task {
            Job::Create(preview) => (s::create_from(preview.pdfs.len()), s::CREATE_PROJECT),
            Job::Rename(_) => (s::RENAME_PROJECT.to_owned(), s::SAVE),
        };
        let name =
            labelled(s::PROJECT_NAME).child(field(&self.input, s::PROJECT_NAME, None, window, cx));
        let body = match &self.task {
            Job::Rename(_) => vec![name],
            Job::Create(preview) => {
                let hint = preview.suggested_name.is_some().then(|| {
                    div()
                        .text(text::LABEL)
                        .text_color(t.text_tertiary)
                        .child(s::NAME_HINT)
                });
                let mut parts = vec![name.children(hint), self.folder_part(cx)];
                if !preview.pdfs.is_empty() {
                    parts.push(Self::files_part(preview, cx));
                }
                parts
            }
        };
        let ready = !self.busy && !self.name(cx).is_empty();
        frame(title.into(), metrics::DIALOG_WIDE_W, cx)
            .on_action(cx.listener(|this, _: &ListConfirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(DismissEvent)))
            .children(body)
            .children(self.error.clone().map(|error| {
                div()
                    .h_row()
                    .gap(px(space::S8))
                    .text_color(t.danger)
                    .child(icon(IconName::CircleAlert, size::ICON, t.danger))
                    .child(div().flex_1().child(error))
            }))
            .child(
                buttons()
                    .child(
                        Button::new("cancel", s::CANCEL)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                    )
                    .child(
                        Button::new("confirm", primary)
                            .primary()
                            .key(keys::CONFIRM)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, _, cx| this.confirm(cx))),
                    ),
            )
    }
}

/// Hộp chỉ có chữ và nút: gỡ project, danh sách file bị bỏ qua.
pub struct AskDialog {
    kind: Ask,
    focus: FocusHandle,
}

pub enum Ask {
    Remove(ProjectId, SharedString),
    Skipped(Vec<PathBuf>),
    /// Ghi chú còn chữ chưa nằm ở đâu trên đĩa.
    Unsaved(Vec<SharedString>),
}

impl EventEmitter<DismissEvent> for AskDialog {}
impl EventEmitter<Confirmed> for AskDialog {}

impl Focusable for AskDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl AskDialog {
    pub fn new(kind: Ask, cx: &mut Context<Self>) -> Self {
        Self {
            kind,
            focus: cx.focus_handle(),
        }
    }
}

impl Render for AskDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let close = cx.listener(|_, _: &gpui::ClickEvent, _, cx| cx.emit(DismissEvent));
        let (title, width, body, acts): (SharedString, f32, Vec<AnyElement>, Div) = match &self.kind
        {
            Ask::Remove(id, name) => {
                let id = *id;
                (
                    s::remove_project_title(name).into(),
                    metrics::DIALOG_W,
                    vec![
                        div()
                            .text_color(t.text_secondary)
                            .child(s::REMOVE_PROJECT_BODY)
                            .into_any_element(),
                    ],
                    buttons()
                        .child(
                            // Nút an toàn giữ bàn phím: Enter vội thì không mất gì
                            Button::new("keep", s::KEEP)
                                .track_focus(&self.focus)
                                .on_click(close),
                        )
                        .child(
                            Button::new("remove", s::REMOVE_FROM_ZBOOK)
                                .primary()
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.emit(Confirmed::Remove(id));
                                    cx.emit(DismissEvent);
                                })),
                        ),
                )
            }
            Ask::Unsaved(names) => (
                s::UNSAVED_TITLE.into(),
                metrics::DIALOG_W,
                std::iter::once(
                    div()
                        .text_color(t.text_secondary)
                        .child(s::UNSAVED_BODY)
                        .into_any_element(),
                )
                .chain((names.iter()).map(|n| div().truncate().child(n.clone()).into_any_element()))
                .collect(),
                buttons()
                    .child(Button::new("quit", s::UNSAVED_QUIT).on_click(cx.listener(
                        |_, _, _, cx| {
                            cx.emit(Confirmed::Quit);
                            cx.emit(DismissEvent);
                        },
                    )))
                    .child(
                        Button::new("stay", s::UNSAVED_STAY)
                            .primary()
                            .track_focus(&self.focus)
                            .on_click(close),
                    ),
            ),
            Ask::Skipped(paths) => (
                s::SKIPPED_TITLE.into(),
                metrics::DIALOG_W,
                std::iter::once(
                    div()
                        .text_color(t.text_secondary)
                        .child(s::SKIPPED_BODY)
                        .into_any_element(),
                )
                .chain(paths.iter().map(|p| {
                    let name = p.file_name().unwrap_or(p.as_os_str());
                    div()
                        .truncate()
                        .child(name.to_string_lossy().into_owned())
                        .into_any_element()
                }))
                .collect(),
                buttons().child(
                    Button::new("close", s::CLOSE)
                        .primary()
                        .track_focus(&self.focus)
                        .on_click(close),
                ),
            ),
        };
        frame(title, width, cx)
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(DismissEvent)))
            .children(body)
            .child(acts)
    }
}

/// Đánh dấu theo khoảng trang, cho PDF không có mục lục.
pub struct RangeDialog {
    models: Models,
    doc: DocId,
    title: SharedString,
    total: u32,
    from: Entity<InputState>,
    to: Entity<InputState>,
    mark: PageMark,
}

impl EventEmitter<DismissEvent> for RangeDialog {}

impl Focusable for RangeDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.from.focus_handle(cx)
    }
}

impl RangeDialog {
    pub fn new(models: Models, pdf: &PdfItem, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let total = pdf.page_count.unwrap_or(0);
        // Gợi ý khoảng chưa đọc đầu tiên tới hết file
        let read = pdf.read.iter().chain(&pdf.skipped);
        let first = (0..total).find(|p| read.clone().all(|r| !r.contains(p)));
        let mut number = |n: u32| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(n.to_string()));
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.confirm(window, cx),
                _ => cx.notify(),
            })
            .detach();
            input
        };
        let (from, to) = (number(first.unwrap_or(0) + 1), number(total));
        from.update(cx, |input, cx| input.select_all(window, cx));
        Self {
            models,
            doc: pdf.id,
            title: pdf.title.clone(),
            total,
            from,
            to,
            mark: PageMark::Read,
        }
    }

    /// Khoảng đang gõ, `None` khi chưa hợp lệ.
    pub fn pages(&self, cx: &App) -> Option<Range<u32>> {
        let number = |input: &Entity<InputState>| input.read(cx).value().trim().parse::<u32>().ok();
        let (from, to) = (number(&self.from)?, number(&self.to)?);
        (1 <= from && from <= to && to <= self.total).then(|| from - 1..to)
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pages) = self.pages(cx) else { return };
        let count = pages.end - pages.start;
        let said = match self.mark {
            PageMark::Read => s::marked_read(count, &self.title),
            PageMark::Unread => s::marked_unread(count, &self.title),
            PageMark::Skip => s::skipped(count, &self.title),
            PageMark::Count => s::counted(count, &self.title),
        };
        let action = MarkPages {
            marks: vec![Mark {
                doc: self.doc,
                pages,
                mark: self.mark,
            }],
            said: said.into(),
        };
        cx.emit(DismissEvent);
        self.models.dispatch(action, window, cx);
    }
}

impl Render for RangeDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let view = cx.entity();
        let pages = self.pages(cx);
        let count = pages.as_ref().map_or(0, |p| p.end - p.start);
        let number = |input, label| {
            div()
                .w(px(metrics::NUMBER_W))
                .child(field(input, label, None, window, cx))
        };
        let kinds = [
            (PageMark::Read, s::READ),
            (PageMark::Unread, s::UNREAD),
            (PageMark::Skip, s::SKIPPED_PAGES),
        ];
        let kinds = segmented("mark-as", &kinds, self.mark, cx, move |mark, _, cx| {
            view.update(cx, |this, cx| {
                this.mark = mark;
                cx.notify();
            })
        });
        frame(
            s::mark_range_title(&self.title).into(),
            metrics::DIALOG_W,
            cx,
        )
        .on_action(cx.listener(|this, _: &ListConfirm, window, cx| this.confirm(window, cx)))
        .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(DismissEvent)))
        .child(
            div()
                .h_row()
                .gap(px(space::S8))
                .text_color(t.text_secondary)
                .child(s::FROM_PAGE)
                .child(number(&self.from, s::FROM_PAGE))
                .child(s::TO_PAGE)
                .child(number(&self.to, s::TO_PAGE))
                .child(s::out_of(self.total)),
        )
        .child(
            div()
                .id("mark-kinds")
                .role(Role::RadioGroup)
                .aria_label(s::MARK_AS)
                .flex()
                .mt(px(space::S4))
                .child(kinds),
        )
        .child(
            buttons()
                .child(
                    Button::new("cancel", s::CANCEL)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                )
                .child(
                    Button::new("confirm", s::mark_n_pages(count))
                        .primary()
                        .disabled(pages.is_none())
                        .on_click(cx.listener(|this, _, window, cx| this.confirm(window, cx))),
                ),
        )
    }
}
