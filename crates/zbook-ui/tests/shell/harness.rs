use gpui::{
    Action, AnyWindowHandle, App, AppContext, Bounds, Entity, ExternalPaths, FileDropEvent,
    InputEvent, Modifiers, MouseButton, Pixels, Point, TestAppContext, Window, WindowBounds,
    WindowOptions, point, px, size,
};
use gpui_kit::test::{ClickOptions, TestEventExt, TestWindowExt};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use zbook_core::workspace::TabKind;
use zbook_core::{DocId, NoteId};
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::model::library::Group;
use zbook_ui::service::{Entry, ItemId};
use zbook_ui::views::shell::{Options, Shell};

pub const TEXTBOOK: ItemId = ItemId::Pdf(DocId(1));
pub const SLIDES: ItemId = ItemId::Pdf(DocId(2));
pub const ENGLISH: ItemId = ItemId::Pdf(DocId(3));
pub const EXERCISES: ItemId = ItemId::Pdf(DocId(4));
pub const EXPECTATION: ItemId = ItemId::Note(NoteId(1));
pub const DISTRIBUTIONS: ItemId = ItemId::Note(NoteId(2));

pub struct Zbook {
    pub window: AnyWindowHandle,
    pub shell: Entity<Shell>,
    pub service: Rc<MemoryLibrary>,
}

impl Zbook {
    /// Mở app, dừng ở trang chủ.
    pub fn start(library: MemoryLibrary, cx: &mut TestAppContext) -> Self {
        Self::launch(library, Options::default(), (1440.0, 900.0), cx)
    }

    /// Mở app với project mẫu, đang ở trang tổng quan.
    pub fn home(cx: &mut TestAppContext) -> Self {
        Self::with(MemoryLibrary::sample(), (1440.0, 900.0), cx)
    }

    /// Bố cục lần trước: giáo trình và bài tập (xem trước) bên trái, ghi chú bên phải.
    pub fn reading(cx: &mut TestAppContext) -> Self {
        let this = Self::home(cx);
        this.act(zbook_ui::actions::ContinueReading, cx);
        this
    }

    pub fn with(library: MemoryLibrary, view: (f32, f32), cx: &mut TestAppContext) -> Self {
        Self::with_options(library, Options::default(), view, cx)
    }

    /// Mở app rồi vào trang tổng quan của project đầu tiên, nếu có.
    pub fn with_options(
        library: MemoryLibrary,
        options: Options,
        view: (f32, f32),
        cx: &mut TestAppContext,
    ) -> Self {
        let this = Self::launch(library, options, view, cx);
        let first = this.on(cx, |_, cx| {
            let library = this.shell.read(cx).models.library.read(cx);
            library.projects.first().map(|p| p.id)
        });
        if let Some(first) = first {
            this.act(zbook_ui::actions::OpenProject(first), cx);
            this.act(zbook_ui::actions::GoHome, cx);
            this.service.forget_calls();
        }
        this
    }

    fn launch(
        library: MemoryLibrary,
        shell_options: Options,
        view: (f32, f32),
        cx: &mut TestAppContext,
    ) -> Self {
        let service = Rc::new(library);
        let shared = service.clone();
        let opened = cx.update(|cx| {
            gpui_kit::init(cx);
            zbook_ui::actions::bind_keys(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::default(),
                    size: size(px(view.0), px(view.1)),
                })),
                ..WindowOptions::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| Shell::new(shared, shell_options, window, cx))
            })
        });
        cx.run_until_parked();
        let (window, shell) = cx
            .foreground_executor()
            .block_test(opened)
            .expect("mở được cửa sổ thử");
        let this = Self {
            window,
            shell,
            service,
        };
        // Máy chạy test có thể đang tắt hiệu ứng, như Windows trên CI: test không được phụ thuộc vào đó
        cx.update(|cx| cx.set_reduce_motion(false));
        this.settle(cx);
        this
    }

    /// Chạy hết việc đang chờ và mọi chuyển động.
    pub fn settle(&self, cx: &mut TestAppContext) {
        for _ in 0..4 {
            cx.run_until_parked();
            self.on(cx, |window, cx| window.render_frame(cx));
            cx.executor().advance_clock(Duration::from_millis(250));
        }
        cx.run_until_parked();
        self.on(cx, |window, cx| window.render_frame(cx));
    }

    pub fn on<T>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App) -> T) -> T {
        cx.update_window(self.window, |_, window, cx| f(window, cx))
            .expect("cửa sổ thử còn mở")
    }

    pub fn act(&self, action: impl Action, cx: &mut TestAppContext) {
        self.on(cx, |window, cx| {
            let models = self.shell.read(cx).models.clone();
            models.dispatch(action, window, cx);
        });
        self.settle(cx);
    }

    pub fn press(&self, keys: &str, cx: &mut TestAppContext) {
        for key in keys.split(' ') {
            self.on(cx, |window, cx| window.press(key, cx));
            self.settle(cx);
        }
    }

    pub fn typed(&self, text: &str, cx: &mut TestAppContext) {
        self.on(cx, |window, cx| window.input(text, cx));
        self.settle(cx);
    }

    /// Mỗi pane là một chuỗi tab: `*` là tab đang hiện, `~` là tab xem trước.
    pub fn panes(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.on(cx, |_, cx| {
            let models = &self.shell.read(cx).models;
            let (layout, library) = (models.layout.read(cx), models.library.read(cx));
            let describe = |pane: &zbook_core::workspace::Pane| {
                pane.tabs
                    .iter()
                    .enumerate()
                    .map(|(at, tab)| {
                        let on = if at == pane.active { "*" } else { "" };
                        let look = if tab.preview { "~" } else { "" };
                        format!("{on}{look}{}", library.tab_title(tab.kind))
                    })
                    .collect::<Vec<_>>()
                    .join(" | ")
            };
            layout.panes().iter().map(describe).collect()
        })
    }

    pub fn focused(&self, cx: &mut TestAppContext) -> usize {
        self.on(cx, |_, cx| {
            self.shell
                .read(cx)
                .models
                .layout
                .read(cx)
                .workspace
                .focused()
        })
    }

    pub fn shows_home(&self, cx: &mut TestAppContext) -> bool {
        self.on(cx, |_, cx| {
            self.shell.read(cx).models.layout.read(cx).shows_home()
        })
    }

    /// Tên các hàng của một nhóm trong sidebar.
    pub fn rows(&self, group: Group, cx: &mut TestAppContext) -> Vec<String> {
        self.on(cx, |_, cx| {
            let library = self.shell.read(cx).models.library.read(cx);
            library
                .items(group)
                .into_iter()
                .filter_map(|item| library.title(item))
                .map(|title| title.to_string())
                .collect()
        })
    }

    /// Thông báo đang hiện, và nút của nó.
    pub fn toast(&self, cx: &mut TestAppContext) -> Option<(String, Option<String>)> {
        self.on(cx, |_, cx| {
            let toast = self.shell.read(cx).toast.read(cx).toast.as_ref()?;
            let action = toast.action.as_ref().map(|(label, _)| label.to_string());
            Some((toast.text.to_string(), action))
        })
    }

    // Chuột

    pub fn row(&self, entry: impl Into<Entry>, cx: &mut TestAppContext) -> Point<Pixels> {
        let entry = entry.into();
        self.on(cx, |window, cx| {
            let rows = self.shell.read(cx).sidebar.read(cx).rows();
            let at = rows.iter().position(|r| r.entry == entry);
            let at = at.expect("hàng có trong sidebar");
            window.find(("tree", at)).bounds().center()
        })
    }

    /// Mọi thư mục và những gì đang thấy bên trong, mỗi cấp thụt vào hai dấu cách. File ở ngoài cùng thì bỏ qua.
    pub fn tree(&self, cx: &mut TestAppContext) -> Vec<String> {
        let loose = |line: &String| !line.starts_with("  ") && !line.ends_with('/');
        let mut all = self.sidebar(cx);
        all.retain(|line| !loose(line));
        all.iter()
            .map(|l| l.trim_end_matches('/').to_owned())
            .collect()
    }

    /// Cả cây trong sidebar. Tên thư mục có `/` ở cuối.
    pub fn sidebar(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.on(cx, |_, cx| {
            let shell = self.shell.read(cx);
            let library = shell.models.library.read(cx);
            let rows = shell.sidebar.read(cx).rows();
            let line = |row: &zbook_ui::model::tree::Row| {
                let title = library.entry_title(row.entry).unwrap_or_default();
                let end = if row.entry.folder().is_some() {
                    "/"
                } else {
                    ""
                };
                format!("{}{title}{end}", "  ".repeat(row.depth))
            };
            rows.iter().map(line).collect()
        })
    }

    /// Thư mục có tên này.
    pub fn folder(&self, name: &str, cx: &mut TestAppContext) -> Entry {
        self.on(cx, |_, cx| {
            let library = self.shell.read(cx).models.library.read(cx);
            let found = library.folders().iter().find(|f| f.name.as_ref() == name);
            Entry::Folder(found.expect("có thư mục này").id)
        })
    }

    pub fn tab(&self, kind: impl Into<TabKind>, cx: &mut TestAppContext) -> Point<Pixels> {
        let kind = kind.into();
        self.on(cx, |window, cx| {
            let layout = self.shell.read(cx).models.layout.read(cx);
            let tab = layout
                .panes()
                .iter()
                .flat_map(|p| &p.tabs)
                .find(|t| t.kind == kind)
                .expect("tab đang mở");
            window.find(("tab", tab.id.0 as usize)).bounds().center()
        })
    }

    /// Vùng nội dung của một pane, dưới dải tab.
    pub fn pane(&self, index: usize, cx: &mut TestAppContext) -> Bounds<Pixels> {
        self.on(cx, |_, cx| {
            let geometry = self.shell.read(cx).models.geometry.borrow();
            geometry.panes[index].content()
        })
    }

    pub fn click(&self, at: Point<Pixels>, options: ClickOptions, cx: &mut TestAppContext) {
        self.on(cx, |window, cx| {
            window.change_modifiers(options.modifiers(), cx);
            window.pointer_move(at, None, cx);
            for count in 1..=options.count() {
                window.dispatch_event(
                    gpui::MouseDownEvent {
                        button: options.button(),
                        position: at,
                        modifiers: options.modifiers(),
                        click_count: count,
                        first_mouse: false,
                    }
                    .to_platform_input(),
                    cx,
                );
                window.render_frame(cx);
                window.dispatch_event(
                    gpui::MouseUpEvent {
                        button: options.button(),
                        position: at,
                        modifiers: options.modifiers(),
                        click_count: count,
                    }
                    .to_platform_input(),
                    cx,
                );
                window.render_frame(cx);
            }
            window.change_modifiers(Modifiers::default(), cx);
        });
        self.settle(cx);
    }

    /// Nhấn rồi di tới `to` nhưng chưa thả.
    pub fn lift(&self, from: Point<Pixels>, to: Point<Pixels>, cx: &mut TestAppContext) {
        self.on(cx, |window, cx| {
            window.pointer_move(from, None, cx);
            window.pointer_down(from, MouseButton::Left, cx);
            window.pointer_move(from + point(px(5.0), px(0.0)), Some(MouseButton::Left), cx);
            window.pointer_move(to, Some(MouseButton::Left), cx);
        });
    }

    pub fn release(&self, at: Point<Pixels>, cx: &mut TestAppContext) {
        self.on(cx, |window, cx| {
            window.pointer_up(at, MouseButton::Left, cx)
        });
        self.settle(cx);
    }

    pub fn drag(&self, from: Point<Pixels>, to: Point<Pixels>, cx: &mut TestAppContext) {
        self.lift(from, to, cx);
        self.release(to, cx);
    }

    /// Thả file từ hệ điều hành.
    pub fn drop_files(&self, paths: &[&str], at: Point<Pixels>, cx: &mut TestAppContext) {
        let paths = ExternalPaths(paths.iter().map(PathBuf::from).collect());
        self.on(cx, |window, cx| {
            let steps = [
                FileDropEvent::Entered {
                    position: at,
                    paths,
                },
                FileDropEvent::Pending { position: at },
                FileDropEvent::Submit { position: at },
            ];
            for step in steps {
                window.dispatch_event(step.to_platform_input(), cx);
                window.render_frame(cx);
            }
        });
        self.settle(cx);
    }
}
