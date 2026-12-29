//! Khung cửa sổ: thanh tiêu đề, sidebar, vùng pane, lớp nổi. Mọi action có tên đi qua `shell_actions`.

use super::context_menu::ContextMenu;
use super::dialogs::Confirmed;
use super::drag_layer::DragLayer;
use super::home::Home;
use super::panes::{PaneArea, PanesEvent};
use super::placeholder::{ContentProvider, Placeholders};
use super::popup::{Place, Popup};
use super::sidebar::{Sidebar, SidebarEvent};
use super::start::Start;
use super::titlebar::TitleBar;
use super::toast::{Toast, ToastView};
use super::welcome::empty_project;
use crate::actions::{Quit, SHELL};
use crate::ai::AiService;
use crate::listen::ListenService;
use crate::model::drag::{Dropped, SharedGeometry};
use crate::model::layout::Layout;
use crate::model::library::Library;
use crate::model::listen::Exported;
use crate::model::menus::{Menus, OpenMenu};
use crate::model::prefs::{Prefs, SaveFailed};
use crate::model::reading::ReadPlace;
use crate::model::{Ai, Drag, Listen, Models, Reading, Search, Setup};
use crate::service::{
    AppEvent, Entry, JobState, LibraryService, Move, NewFolder, PdfItem, ProjectData, SavedLayout,
    Settings,
};
use crate::strings as s;
use crate::theme::tokens::{font, motion, size, space, text};
use crate::theme::tween::Tween;
use crate::theme::{StyledExt, metrics, still, theme, tokens};
use anyhow::Result;
use gpui::{
    AnyView, App, AppContext, Bounds, Context, CursorStyle, DismissEvent, Entity, EntityId,
    EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render,
    ScrollEvent, SharedString, StyleRefinement, Styled, Subscription, Task, Window, anchored,
    canvas, deferred, div, point, prelude::FluentBuilder, px, rgba,
};
use gpui_kit::TestSupportExt;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use zbook_core::reading::ReadEvent;
use zbook_core::{FolderId, NoteId, ProjectId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupKind {
    Menu,
    Projects,
    QuickOpen,
    Dialog,
    Settings,
    Jobs,
    MoveTo,
}

pub(super) struct Open {
    pub view: AnyView,
    pub kind: PopupKind,
    place: Place,
    /// Chỗ bàn phím đứng trước khi mở lớp này.
    back: Option<FocusHandle>,
    _events: Vec<Subscription>,
}

/// Một bước để Hoàn tác.
pub(super) enum Undo {
    Removed(Box<Removed>),
    /// Đưa các dòng về chỗ cũ; `drop` là thư mục đã tạo cho lần gom đó.
    Move {
        back: Vec<Move>,
        drop: Option<FolderId>,
    },
    /// Dựng lại thư mục vừa gỡ.
    Folder {
        new: NewFolder,
        open: bool,
    },
}

/// PDF vừa gỡ.
pub(super) struct Removed {
    pub removed: PdfItem,
    pub before: SavedLayout,
    pub after: SavedLayout,
    pub home: bool,
}

pub struct Options {
    /// App tự vẽ nút cửa sổ.
    pub window_controls: bool,
    pub content: Rc<dyn ContentProvider>,
    /// `None`: không có phần AI.
    pub ai: Option<Rc<dyn AiService>>,
    /// `None`: không có phần nghe sách.
    pub listen: Option<Rc<dyn ListenService>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            window_controls: true,
            content: Rc::new(Placeholders),
            ai: None,
            listen: None,
        }
    }
}

/// Lượt ghi thời gian đọc đang chờ.
type Recording = (ProjectId, Vec<ReadEvent>, Task<Result<Vec<PdfItem>>>);

/// Lượt ghi chỗ đang đọc đang chờ.
type SavingPlace = (ProjectId, ReadPlace, Task<Result<Vec<PdfItem>>>);

pub struct Shell {
    pub models: Models,
    pub sidebar: Entity<Sidebar>,
    pub panes: Entity<PaneArea>,
    pub drag_layer: Entity<DragLayer>,
    pub toast: Entity<ToastView>,
    titlebar: Entity<TitleBar>,
    home: Entity<Home>,
    pub start: Entity<Start>,
    pub(super) popup: Option<Open>,
    /// Bước cuối cùng là bước vừa làm. Số kèm theo để nút trên toast hoàn tác đúng bước của nó.
    pub(super) undo: Vec<(u64, Undo)>,
    pub(super) last_undo: u64,
    /// Số lần đã nhờ dời dòng trong cây.
    pub(super) tree_moves: u64,
    /// Sidebar hiện nổi trên các pane khi cửa sổ không đủ chỗ.
    pub(super) peek: bool,
    pub(super) side_width: f32,
    resizing_side: bool,
    /// Bề rộng đang thấy của sidebar.
    side: Tween<f32>,
    pub(super) loaded: bool,
    /// File hệ điều hành đưa vào trước khi app nạp xong.
    pub(super) waiting: Vec<PathBuf>,
    /// Số lần mở project, để kết quả nạp chậm của lần trước không đè lần sau.
    pub(super) opening: u64,
    /// Đã gọi mở một project mà chưa hiện nó.
    pub(super) entering: bool,
    layout_save: Option<Task<()>>,
    /// Đang chờ đọc lại danh sách project ở trang chủ.
    refreshing: Option<Task<()>>,
    /// Đang chờ ghi nốt chữ để thoát.
    pub(super) quitting: Option<Task<()>>,
    /// Thời gian đọc chưa ghi được, thử lại ở nhịp sau.
    pub(super) unsaved_reading: Vec<ReadEvent>,
    /// Tên ghi chú của các project đã rời: ghi chú chưa lưu được vẫn còn trong bộ nhớ, và lúc thoát phải gọi đúng tên.
    pub(super) left_notes: HashMap<NoteId, SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.models.root.clone()
    }
}

impl Shell {
    pub fn new(
        service: Rc<dyn LibraryService>,
        options: Options,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = Settings::default();
        let side_width = settings.sidebar_width;
        let appearance = window.appearance();
        let library = cx.new(|_| Library::new(service.clone()));
        let layout = cx.new(|_| Layout::load(SavedLayout::default(), true, |_| true));
        let prefs = cx.new(|cx| Prefs::new(settings, appearance, service.clone(), cx));
        let search = cx.new(|_| Search::default());
        let reading = {
            let (layout, library, search) = (layout.clone(), library.clone(), search.clone());
            let service = service.clone();
            cx.new(|cx| Reading::new(layout, library, search, service, cx))
        };
        let ai = cx.new(|cx| Ai::new(options.ai, cx));
        let listen = cx.new(|cx| Listen::new(options.listen, &ai, &layout, cx));
        let models = Models {
            library,
            layout,
            prefs,
            drag: cx.new(|_| Drag::default()),
            search,
            reading,
            menus: cx.new(|_| Menus),
            ai,
            listen,
            setup: cx.new(|_| Setup::new(service.clone())),
            geometry: SharedGeometry::default(),
            service,
            root: cx.focus_handle(),
        };
        let sidebar = cx.new(|cx| Sidebar::new(models.clone(), cx));
        let panes = cx.new(|cx| PaneArea::new(models.clone(), options.content, cx));
        let subscriptions = vec![
            cx.observe(&models.library, |_, _, cx| cx.notify()),
            cx.observe_in(&models.layout, window, |this, _, _, cx| {
                this.save_layout_soon(cx);
                cx.notify();
            }),
            cx.observe(&models.prefs, |_, _, cx| cx.notify()),
            cx.subscribe(&models.prefs, |this, _, failed: &SaveFailed, cx| {
                this.say(Toast::error(s::failed(&failed.0)), cx)
            }),
            cx.subscribe(&models.listen, |this, _, event: &Exported, cx| {
                this.exported(event, cx)
            }),
            cx.subscribe_in(
                &models.drag,
                window,
                |this, _, dropped: &Dropped, window, cx| this.dropped(dropped, window, cx),
            ),
            cx.subscribe_in(&sidebar, window, |this, _, event, window, cx| {
                this.sidebar_event(event, window, cx)
            }),
            cx.subscribe_in(&panes, window, |this, _, event, window, cx| match event {
                PanesEvent::Menu { entries, at } => {
                    this.menu(std::mem::take(&mut *entries.borrow_mut()), *at, window, cx)
                }
                PanesEvent::Focus => this.focus_main(window, cx),
            }),
            cx.subscribe_in(
                &models.menus,
                window,
                |this, _, open: &OpenMenu, window, cx| {
                    this.menu(
                        std::mem::take(&mut *open.entries.borrow_mut()),
                        open.at,
                        window,
                        cx,
                    )
                },
            ),
            cx.observe_window_appearance(window, |this, window, cx| {
                let appearance = window.appearance();
                this.models
                    .prefs
                    .update(cx, |prefs, cx| prefs.set_appearance(appearance, cx));
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                let active = window.is_window_active();
                this.models.ai.read(cx).set_active(active);
                if active {
                    crate::platform::follow_reduced_motion(cx);
                    this.models.service.check_files();
                    // Vừa quay lại từ Terminal thì có thể đã cài xong
                    this.models.setup.update(cx, |setup, cx| {
                        if setup.ocr_missing() {
                            setup.check(cx);
                        }
                    });
                }
            }),
            cx.on_focus_lost(window, |this, window, cx| {
                // Thứ đang giữ bàn phím vừa biến mất: nút "Tải" thì hộp chứa nó giữ tiếp,
                // cả thẻ AI (khi tắt AI) thì về cửa sổ đang xem
                let around = window.focus_lost_restore_target(cx);
                match around.filter(|around| *around != this.models.root) {
                    Some(around) => window.focus(&around, cx),
                    None if this.popup.is_none() => this.focus_main(window, cx),
                    None => {}
                }
            }),
            cx.on_app_quit(|this, cx| {
                let save = this.save_layout_now(cx);
                let mut events = std::mem::take(&mut this.unsaved_reading);
                events.extend(this.models.reading.update(cx, |r, _| r.flush()));
                events.extend(this.models.listen.update(cx, |l, _| {
                    l.stop();
                    l.take_heard()
                }));
                let read = this.record(events, cx);
                let places = this.save_places(true, cx);
                async move {
                    for (_, _, place) in places {
                        place.await.ok();
                    }
                    if let Some((_, _, read)) = read {
                        read.await.ok();
                    }
                    if let Some(save) = save {
                        save.await.ok();
                    }
                }
            }),
        ];
        crate::platform::follow_reduced_motion(cx);
        // App một cửa sổ: đóng là thoát. Thoát khi cửa sổ còn sống thì `on_app_quit` mới kịp ghi bố cục
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |shell, cx| shell.quit(&Quit, window, cx))
                .is_err()
        });
        let now = cx.background_executor().now();
        let mut this = Self {
            titlebar: cx.new(|cx| TitleBar::new(models.clone(), options.window_controls, cx)),
            home: cx.new(|cx| Home::new(models.clone(), cx)),
            start: cx.new(|cx| Start::new(models.clone(), window, cx)),
            drag_layer: cx.new(|cx| DragLayer::new(models.clone(), cx)),
            toast: cx.new(|_| ToastView::new(models.clone())),
            sidebar,
            panes,
            models,
            popup: None,
            undo: Vec::new(),
            last_undo: 0,
            tree_moves: 0,
            peek: false,
            side_width,
            resizing_side: false,
            side: Tween::new(0.0, 0.0, motion::LAYOUT, now),
            loaded: false,
            waiting: Vec::new(),
            opening: 0,
            entering: false,
            layout_save: None,
            refreshing: None,
            quitting: None,
            unsaved_reading: Vec::new(),
            left_notes: HashMap::new(),
            _subscriptions: subscriptions,
        };
        this.start(window, cx);
        this
    }

    /// Đếm thời gian đọc các trang đang nhìn thấy.
    fn count_reading(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut failing = false;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(metrics::READ_TICK_MS))
                    .await;
                let task = this.update_in(cx, |this, window, cx| {
                    let on = window.is_window_active();
                    let mut events = std::mem::take(&mut this.unsaved_reading);
                    events.extend(this.models.reading.update(cx, |r, cx| r.tick(on, cx)));
                    events.extend(this.models.listen.update(cx, |l, _| l.take_heard()));
                    this.save_places(false, cx).into_iter().for_each(|saving| {
                        this.watch_place(saving, cx);
                    });
                    this.record(events, cx)
                });
                let Ok(task) = task else { return };
                let Some((project, events, task)) = task else {
                    continue;
                };
                let result = task.await;
                let alive = this.update(cx, |this, cx| match result {
                    Ok(items) => {
                        failing = false;
                        this.show_pdfs(project, items, cx);
                    }
                    Err(error) => {
                        // Bộ đếm đã coi là phát xong: giữ lại để ghi ở nhịp sau, và chỉ báo một lần
                        this.unsaved_reading.splice(0..0, events);
                        if !std::mem::replace(&mut failing, true) {
                            this.say(Toast::error(s::failed(&error.to_string())), cx);
                        }
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    pub(super) fn record(&mut self, events: Vec<ReadEvent>, cx: &App) -> Option<Recording> {
        if events.is_empty() {
            return None;
        }
        let Some(project) = self.models.library.read(cx).project_id() else {
            self.unsaved_reading = events;
            return None;
        };
        let task = (self.models.service).record_reading(project, events.clone(), cx);
        Some((project, events, task))
    }

    /// Ghi chỗ đang đọc của các PDF đang mở.
    pub(super) fn save_places(&mut self, now: bool, cx: &mut Context<Self>) -> Vec<SavingPlace> {
        let Some(project) = self.models.library.read(cx).project_id() else {
            return Vec::new();
        };
        let places = self.models.reading.update(cx, |r, _| r.places(now));
        (places.into_iter())
            .map(|place| {
                let task = self.models.service.save_place(project, place, cx);
                (project, place, task)
            })
            .collect()
    }

    /// Hỏng thì thử lại ở nhịp sau, không báo: mất mát nhiều nhất là chỗ đọc của lần trước.
    pub(super) fn watch_place(&self, (project, place, task): SavingPlace, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(items) => this.show_pdfs(project, items, cx),
                Err(_) => (this.models.reading).update(cx, |r, _| r.place_not_saved(place)),
            })
            .ok();
        })
        .detach();
    }

    /// Thay các hàng PDF vừa đổi. Đã sang project khác thì bỏ.
    pub(super) fn show_pdfs(
        &mut self,
        project: ProjectId,
        items: Vec<crate::service::PdfItem>,
        cx: &mut Context<Self>,
    ) {
        self.models.library.update(cx, |library, cx| {
            if library.project_id() != Some(project) {
                return;
            }
            let changed = items
                .into_iter()
                .fold(false, |any, i| library.replace_pdf(i) | any);
            if changed {
                cx.notify();
            }
        });
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.count_reading(window, cx);
        let task = self.models.service.startup(cx);
        self.run(task, window, cx, |this, startup, window, cx| {
            this.side_width = startup
                .settings
                .sidebar_width
                .clamp(size::SIDEBAR_MIN, size::SIDEBAR_MAX);
            this.fit_sidebar(cx);
            this.models.prefs.update(cx, |prefs, cx| {
                prefs.settings = startup.settings;
                crate::theme::apply(prefs.settings.theme, prefs.appearance, cx);
                cx.notify();
            });
            this.models.library.update(cx, |library, cx| {
                library.projects = startup.projects;
                library.jobs = startup.jobs;
                cx.notify();
            });
            this.loaded = true;
            // Mở app là vào trang chủ, chưa mở project nào
            this.show_project(None, true, window, cx);
            this.models.setup.update(cx, |setup, cx| setup.check(cx));
            if let Some(notice) = startup.notice {
                this.say(Toast::error(notice), cx);
            }
            let now = cx.background_executor().now();
            let width = this.docked(window, cx);
            this.side = Tween::new(width, width, motion::LAYOUT, now);
            let waiting = std::mem::take(&mut this.waiting);
            this.open_files(waiting, window, cx);
        });
        let Some(events) = self.models.service.events() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            while let Ok(first) = events.recv_async().await {
                // Gộp theo khung hình: OCR và lập chỉ mục có thể báo hàng trăm lần mỗi giây
                cx.background_executor()
                    .timer(Duration::from_millis(metrics::FRAME_MS))
                    .await;
                let batch: Vec<_> = std::iter::once(first).chain(events.try_iter()).collect();
                let alive = this.update(cx, |this, cx| {
                    for event in &batch {
                        match event {
                            AppEvent::Failed(why) => this.say(Toast::error(why.clone()), cx),
                            AppEvent::Jobs(jobs) => this.recheck_ocr(&jobs.state, cx),
                            AppEvent::Pdf { .. } | AppEvent::PdfAdded { .. } => {
                                this.refresh_projects_soon(cx)
                            }
                            _ => {}
                        }
                    }
                    this.models.library.update(cx, |library, cx| {
                        let mut changed = false;
                        for event in batch {
                            changed |= library.apply(event);
                        }
                        if changed {
                            cx.notify();
                        }
                    });
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Việc nhận dạng vừa bị chặn: có thể Tesseract vừa bị gỡ.
    fn recheck_ocr(&self, state: &JobState, cx: &mut Context<Self>) {
        let blocked = |state: &JobState| matches!(state, JobState::OcrBlocked(_));
        if blocked(state) && !blocked(&self.models.library.read(cx).jobs.state) {
            self.models.setup.update(cx, |setup, cx| setup.check(cx));
        }
    }

    /// Đọc lại danh sách project khi đang ở trang chủ: PDF đang nhập làm số trang và bìa đổi dần.
    fn refresh_projects_soon(&mut self, cx: &mut Context<Self>) {
        if self.refreshing.is_some() || self.models.library.read(cx).current.is_some() {
            return;
        }
        self.refreshing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(metrics::GALLERY_REFRESH_MS))
                .await;
            this.update(cx, |this, cx| {
                this.refreshing = None;
                this.refresh_projects(cx);
            })
            .ok();
        }));
    }

    pub(super) fn refresh_projects(&mut self, cx: &mut Context<Self>) {
        let read = self.models.service.projects(cx);
        cx.spawn(async move |this, cx| {
            // Đọc hỏng thì giữ danh sách đang có
            let Ok(projects) = read.await else { return };
            this.update(cx, |this, cx| {
                this.models.library.update(cx, |library, cx| {
                    if library.current.is_none() && library.projects != projects {
                        library.projects = projects;
                        cx.notify();
                    }
                })
            })
            .ok();
        })
        .detach();
    }

    /// Chờ dịch vụ rồi làm tiếp trên luồng giao diện; lỗi thì báo.
    pub(super) fn run<T: 'static>(
        &mut self,
        task: Task<Result<T>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.run_or(task, window, cx, then, |_, _, _| {});
    }

    /// Như [`Self::run`], thêm `failed` để trả lại phần màn hình đã đổi trước khi biết kết quả.
    pub(super) fn run_or<T: 'static>(
        &mut self,
        task: Task<Result<T>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        failed: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| match result {
                Ok(value) => then(this, value, window, cx),
                Err(error) => {
                    failed(this, window, cx);
                    this.say(Toast::error(s::failed(&error.to_string())), cx);
                    this.reload(window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Nạp lại project sau khi một thao tác không ghi được: màn hình phải đúng với thứ đã lưu.
    pub(super) fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Project của kết quả đang chờ có thể vừa mở hỏng: lần mở sau không được tự nhảy
        self.models
            .search
            .update(cx, |search, _| search.waiting = None);
        self.models
            .library
            .update(cx, |library, _| library.landing = None);
        let Some(id) = self.models.library.read(cx).project_id() else {
            return;
        };
        let task = self.models.service.open_project(id, cx);
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(project) = task.await {
                this.update(cx, |this, cx| {
                    this.models.library.update(cx, |library, cx| {
                        library.refresh(project);
                        cx.notify();
                    });
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn show_project(
        &mut self,
        project: Option<ProjectData>,
        home: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.undo.clear();
        // Màn hình vừa có project: kết quả của lần bấm trước đó tới sau thì bỏ
        self.opening += 1;
        self.entering = false;
        let saved = project
            .as_ref()
            .map(|p| p.layout.clone())
            .unwrap_or_default();
        let notice = project.as_ref().and_then(|p| p.notice.clone());
        self.models.library.update(cx, |library, cx| {
            library.show(project);
            cx.notify();
        });
        let library = self.models.library.read(cx);
        let next = Layout::load(saved, home, |item| library.has(item));
        self.models
            .layout
            .update(cx, |layout, cx| layout.replace(next, cx));
        self.models.reading.update(cx, |reading, _| reading.clear());
        (self.models.search).update(cx, |search, cx| search.leave_project(cx));
        (self.panes).update(cx, |panes, cx| panes.leave_project(cx));
        self.land_waiting(cx);
        self.land_page(cx);
        self.focus_main(window, cx);
        if let Some(notice) = notice {
            self.say(Toast::new(notice), cx);
        }
    }

    /// Đưa bàn phím về phần chính: nút Đọc tiếp, nội dung đang mở, hoặc project mở gần nhất ở trang chủ.
    pub(super) fn focus_main(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = if self.models.library.read(cx).current.is_none() {
            self.start.focus_handle(cx)
        } else if self.models.layout.read(cx).shows_home() {
            if self.models.library.read(cx).is_empty_project() {
                self.models.root.clone()
            } else {
                self.home.focus_handle(cx)
            }
        } else {
            self.panes
                .update(cx, |panes, cx| panes.focus_active(window, cx));
            return;
        };
        window.focus(&focus, cx);
    }

    pub fn say(&mut self, toast: Toast, cx: &mut Context<Self>) {
        self.toast.update(cx, |view, cx| view.show(toast, cx));
    }

    fn save_layout_soon(&mut self, cx: &mut Context<Self>) {
        if self.models.library.read(cx).current.is_none() {
            return;
        }
        self.layout_save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(metrics::LAYOUT_SAVE_MS))
                .await;
            let Ok(Some(save)) = this.update(cx, |this, cx| this.save_layout_now(cx)) else {
                return;
            };
            if let Err(error) = save.await {
                this.update(cx, |this, cx| {
                    this.say(Toast::error(s::failed(&error.to_string())), cx)
                })
                .ok();
            }
        }));
    }

    /// Ghi bố cục nếu có thay đổi đang chờ.
    pub(super) fn save_layout_now(&mut self, cx: &mut Context<Self>) -> Option<Task<Result<()>>> {
        self.layout_save.as_ref()?;
        let id = self.models.library.read(cx).project_id()?;
        let layout = self.models.layout.read(cx).save();
        // Không thả tác vụ đang chờ ở đây: hàm này có thể đang chạy bên trong chính nó
        Some(self.models.service.save_layout(id, layout, cx))
    }

    // Lớp nổi

    pub(super) fn show<V: Popup>(
        &mut self,
        view: Entity<V>,
        kind: PopupKind,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let back = match self.popup.take() {
            Some(open) => open.back,
            None => window.focused(cx),
        };
        let id = view.entity_id();
        let events = cx.subscribe_in(
            &view,
            window,
            move |this, _, _: &DismissEvent, window, cx| this.dismiss(id, window, cx),
        );
        window.focus(&view.focus_handle(cx), cx);
        self.popup = Some(Open {
            view: view.into(),
            kind,
            place,
            back,
            _events: vec![events],
        });
        cx.notify();
    }

    pub(super) fn show_dialog<V: Popup + EventEmitter<Confirmed>>(
        &mut self,
        view: Entity<V>,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let events = cx.subscribe_in(&view, window, |this, _, event: &Confirmed, window, cx| {
            this.confirmed(event, window, cx)
        });
        self.show(view, PopupKind::Dialog, place, window, cx);
        if let Some(open) = &mut self.popup {
            open._events.push(events);
        }
    }

    pub(super) fn menu(
        &mut self,
        entries: Vec<crate::ui::MenuEntry>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let models = self.models.clone();
        let view = cx.new(|cx| ContextMenu::new(models, entries, metrics::MENU_W, cx));
        self.show(view, PopupKind::Menu, Place::At(at), window, cx);
    }

    fn dismiss(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .popup
            .as_ref()
            .is_some_and(|p| p.view.entity_id() == id)
        {
            self.close_popup(window, cx);
        }
    }

    pub(super) fn close_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(open) = self.popup.take() else {
            return false;
        };
        self.sidebar.update(cx, |sidebar, cx| {
            let jobs = std::mem::take(&mut sidebar.jobs_open);
            if sidebar.menu_for.take().is_some() || jobs {
                cx.notify();
            }
        });
        match open.back {
            Some(back) => window.focus(&back, cx),
            None => window.focus(&self.models.root, cx),
        }
        cx.notify();
        true
    }

    pub fn popup_kind(&self) -> Option<PopupKind> {
        self.popup.as_ref().map(|p| p.kind)
    }

    pub fn popup_view<V: 'static>(&self) -> Option<Entity<V>> {
        self.popup.as_ref()?.view.clone().downcast().ok()
    }

    fn sidebar_event(&mut self, event: &SidebarEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            SidebarEvent::Menu { entry, at } => self.entry_menu(*entry, *at, window, cx),
            SidebarEvent::Rename {
                entry: Entry::Item(item),
                name,
                then_open,
            } => self.rename(*item, name, *then_open, window, cx),
            SidebarEvent::Rename {
                entry: Entry::Folder(id),
                name,
                ..
            } => self.name_folder(*id, name, window, cx),
            SidebarEvent::Done => window.focus(&self.sidebar.focus_handle(cx), cx),
            SidebarEvent::Read => {
                self.peek = false;
                self.focus_main(window, cx);
            }
        }
    }

    // Bố cục

    fn wants_sidebar(&self, cx: &App) -> bool {
        self.models.library.read(cx).current.is_some()
            && self.models.prefs.read(cx).settings.sidebar_open
    }

    /// Hai pane cần ít nhất 721 px; không đủ thì sidebar nhường chỗ.
    pub(super) fn squeezed(&self, window: &Window, cx: &App) -> bool {
        let layout = self.models.layout.read(cx);
        let room = f32::from(window.viewport_size().width) - self.side_width;
        layout.is_split() && !layout.shows_home() && room < metrics::TWO_PANES_MIN
    }

    /// Bề rộng sidebar đứng cạnh các pane.
    fn docked(&self, window: &Window, cx: &App) -> f32 {
        if self.wants_sidebar(cx) && !self.squeezed(window, cx) {
            self.side_width
        } else {
            0.0
        }
    }

    fn side_handle(&self, x: f32, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let hit = size::DIVIDER_HIT;
        let (accent, on) = (t.accent, self.resizing_side);
        div()
            .id("side-handle")
            .test_support()
            .group("side-handle")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(x - (hit + size::DIVIDER) / 2.0))
            .w(px(hit))
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if event.click_count == 2 {
                        this.set_side_width(size::SIDEBAR, true, cx);
                    } else {
                        this.resizing_side = true;
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px((hit - metrics::TAB_LINE) / 2.0))
                    .w(px(metrics::TAB_LINE))
                    .when(on, |d| d.bg(accent))
                    .group_hover("side-handle", move |d| d.bg(accent)),
            )
    }

    fn fit_sidebar(&self, cx: &mut Context<Self>) {
        let narrow = self.side_width < metrics::SIDE_WORDS;
        self.sidebar.update(cx, |sidebar, cx| {
            if sidebar.narrow != narrow {
                sidebar.narrow = narrow;
                cx.notify();
            }
        });
    }

    fn set_side_width(&mut self, width: f32, save: bool, cx: &mut Context<Self>) {
        self.side_width = width.clamp(size::SIDEBAR_MIN, size::SIDEBAR_MAX).round();
        let now = cx.background_executor().now();
        self.side = Tween::new(self.side_width, self.side_width, motion::LAYOUT, now);
        self.fit_sidebar(cx);
        if save {
            let width = self.side_width;
            self.models.prefs.update(cx, |p, cx| {
                p.update_settings(cx, |s| s.sidebar_width = width)
            });
        }
        cx.notify();
    }

    fn resize_side(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        div()
            .absolute()
            .inset_0()
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let moved = view.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                            if phase.capture() {
                                moved.update(cx, |this, cx| {
                                    let held = event.pressed_button == Some(MouseButton::Left);
                                    this.resizing_side &= held;
                                    this.set_side_width(f32::from(event.position.x), !held, cx);
                                });
                            }
                        });
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase.capture() {
                                view.update(cx, |this, cx| {
                                    this.resizing_side = false;
                                    this.set_side_width(f32::from(event.position.x), true, cx);
                                });
                            }
                        });
                    },
                )
                .size_full(),
            )
    }

    /// Thả kéo hoặc nới dở khi bấm Esc.
    pub(super) fn stop_resizing(&mut self, cx: &mut Context<Self>) -> bool {
        let side = std::mem::take(&mut self.resizing_side);
        if side {
            cx.notify();
        }
        side || self.panes.update(cx, |panes, cx| panes.stop_dividing(cx))
    }

    fn popup_layer(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let open = self.popup.as_ref()?;
        let modal = matches!(open.place, Place::Modal { .. });
        let view = open.view.clone();
        let placed = match open.place {
            Place::At(at) => anchored()
                .position(at)
                .snap_to_window_with_margin(px(space::S8))
                .child(view)
                .into_any_element(),
            Place::TitleLeft => div()
                .absolute()
                .left(px(space::S8 + size::BUTTON + space::S2))
                .top(px(size::TITLEBAR + space::S2))
                .child(view)
                .into_any_element(),
            Place::Foot { left, up } => div()
                .absolute()
                .left(px(left))
                .bottom(px(size::STATUSBAR + up + space::S4))
                .child(view)
                .into_any_element(),
            Place::Top => div()
                .absolute()
                .top(px(metrics::QUICK_OPEN_TOP))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(view)
                .into_any_element(),
            Place::Modal { top } => div()
                .size_full()
                .flex()
                .justify_center()
                .map(|d| match top {
                    Some(top) => d.items_start().pt(px(top)),
                    None => d.items_center(),
                })
                .child(view)
                .into_any_element(),
        };
        Some(
            deferred(
                div()
                    .id("backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .when(modal, |d| d.bg(rgba(metrics::SCRIM)))
                    .on_any_mouse_down(cx.listener(|this, _, window, cx| {
                        this.close_popup(window, cx);
                    }))
                    .child(div().size_full().relative().child(placed)),
            )
            .with_priority(1),
        )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = cx.background_executor().now();
        let view = window.viewport_size();
        let (width, height) = (f32::from(view.width), f32::from(view.height));
        let docked = self.docked(window, cx);
        if (self.side.to - docked).abs() > f32::EPSILON {
            let from = self.side.value(now);
            let instant = still(cx) || !self.loaded;
            self.side = Tween::new(
                if instant { docked } else { from },
                docked,
                motion::LAYOUT,
                now,
            );
        }
        let side = self.side.value(now).round();
        if !self.side.done(now) && self.side.from != self.side.to {
            window.request_animation_frame();
        }
        let squeezed = self.squeezed(window, cx);
        let floating = self.peek && squeezed;
        let has_project = self.models.library.read(cx).current.is_some();
        let area = width - side;
        self.models
            .layout
            .update(cx, |layout, _| layout.area = area);
        let home = self.models.layout.read(cx).shows_home();
        let empty = self.models.library.read(cx).is_empty_project();
        let menu_open = self.popup_kind() == Some(PopupKind::Projects);
        self.titlebar.update(cx, |bar, _| {
            bar.side_shown = docked > 0.0 || floating;
            bar.project_menu_open = menu_open;
        });
        {
            let top = px(size::TITLEBAR);
            let tall = px(height) - top;
            let mut geometry = self.models.geometry.borrow_mut();
            let shown = if floating { self.side_width } else { side };
            geometry.sidebar =
                (shown > 0.0).then(|| Bounds::new(point(px(0.), top), gpui::size(px(shown), tall)));
            geometry.main = Some(Bounds::new(
                point(px(side), top),
                gpui::size(px(area), tall),
            ));
            geometry.has_project = has_project;
            geometry.home = home;
            if home {
                geometry.panes.clear();
            }
        }

        let t = theme(cx);
        let full = || StyleRefinement::default().size_full();
        let edge = t.border_subtle;
        let sidebar = |shown: f32| {
            div()
                .relative()
                .flex_none()
                .h_full()
                .w(px(shown))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(px(self.side_width))
                        .border_r_1()
                        .border_color(edge)
                        .child(self.sidebar.clone().cached(full())),
                )
        };
        let main = if !self.loaded {
            div().into_any_element()
        } else if !has_project {
            self.start.clone().into_any_element()
        } else if home && empty {
            empty_project(&self.models, cx).into_any_element()
        } else if home {
            self.home.clone().cached(full()).into_any_element()
        } else {
            self.panes.clone().cached(full()).into_any_element()
        };
        let has_toast = self.toast.read(cx).toast.is_some();
        let popup = self.popup_layer(cx);
        let actions = super::shell_actions::listeners(div().id("shell"), cx);
        let reading = self.models.reading.downgrade();
        let touch = move |cx: &mut App| {
            reading.update(cx, |reading, cx| reading.touch(cx)).ok();
        };
        let key = touch.clone();
        let t = theme(cx);
        actions
            .track_focus(&self.models.root)
            .key_context(SHELL)
            .capture_key_down(move |_, _, cx| key(cx))
            .child(watch_mouse(touch))
            .size_full()
            .relative()
            .v_stack()
            .overflow_hidden()
            .bg(t.bg_surface)
            .text_color(t.text_primary)
            .font_family(font::UI)
            .text(text::UI)
            .child(
                div()
                    .flex_none()
                    .h(px(size::TITLEBAR))
                    .child(self.titlebar.clone()),
            )
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(side > 0.0 && !floating, |d| d.child(sidebar(side)))
                    .child(div().flex_1().min_w_0().h_full().child(main))
                    .when(side > 0.0 && side >= self.side_width && !floating, |d| {
                        d.child(self.side_handle(side, cx))
                    })
                    .when(floating, |d| {
                        d.child(
                            div()
                                .id("side-backdrop")
                                .absolute()
                                .inset_0()
                                .occlude()
                                .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                                    this.peek = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .occlude()
                                .shadow(t.float_shadow())
                                .child(sidebar(self.side_width)),
                        )
                    }),
            )
            .when(has_toast, |d| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(metrics::TOAST_BOTTOM))
                        .left(px(side))
                        .right_0()
                        .flex()
                        .justify_center()
                        .px(px(space::S16))
                        .child(self.toast.clone()),
                )
            })
            .children(popup)
            .when(self.resizing_side, |d| d.child(self.resize_side(cx)))
            .child(self.drag_layer.clone())
    }
}

/// Báo mỗi khi chuột động đậy, kể cả khi phần tử khác đã nhận sự kiện.
fn watch_mouse(touch: impl Fn(&mut App) + Clone + 'static) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let scroll = touch.clone();
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, _, cx| {
                if phase.capture() {
                    touch(cx);
                }
            });
            window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                if phase.capture() {
                    scroll(cx);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Cỡ nhỏ nhất của cửa sổ, từ token.
pub fn window_min() -> gpui::Size<Pixels> {
    let (w, h) = tokens::size::WINDOW_MIN;
    gpui::size(px(w), px(h))
}
