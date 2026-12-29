//! Zbook: khởi động, nối dịch vụ với giao diện rồi mở cửa sổ.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::{Context as _, Result};
use gpui::{
    AnyWindowHandle, App, AppContext, AsyncApp, Bounds, Entity, Render, Task, TitlebarOptions,
    Window, WindowBounds, WindowDecorations, WindowOptions, px, size,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use zbook::ai::{Site, StoreAi};
use zbook::library::{Backend, StoreLibrary, StoreNotes};
use zbook::listen::StoreListen;
use zbook::log::Log;
use zbook::pdf::Pdfium;
use zbook_ingest::WorkerCommand;
use zbook_platform::dirs::{self, Dirs};
use zbook_platform::quit;
use zbook_platform::single::{self, Claim, Instance, Request};
use zbook_store::notes::trash_bin::OsTrash;
use zbook_ui::ai::AiService;
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::listen::ListenService;
use zbook_ui::service::LibraryService;
use zbook_ui::views::fatal::Fatal;
use zbook_ui::views::note::NoteContent;
use zbook_ui::views::pdf::PdfContent;
use zbook_ui::views::placeholder::{ContentProvider, Placeholders};
use zbook_ui::views::shell::{Options, Shell, window_min};
use zbook_ui::{actions, assets, strings};

/// AI và trình nghe: bản chạy với dữ liệu mẫu có thể không có.
type Helpers = (Option<Rc<dyn AiService>>, Option<Rc<dyn ListenService>>);

/// Cỡ cửa sổ lần mở đầu tiên.
const FIRST_SIZE: (f32, f32) = (1440.0, 900.0);

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1).peekable();
    // Tiến trình con trích chữ và OCR (07 mục 5.1): rẽ trước khi đụng tới giao diện
    if args.peek().is_some_and(|a| a == "--worker") {
        return zbook_ingest::run_worker();
    }
    // Hai tiến trình con của phần nghe sách (`docs/11-nghe-sach.md`)
    if args.peek().is_some_and(|a| a == "--audio-worker") {
        return zbook_audio::worker::run_worker();
    }
    // Trước mọi luồng khác
    let (ask, quit) = flume::bounded(1);
    if let Err(e) = quit::on_request(move || {
        let _ = ask.send(());
    }) {
        eprintln!("zbook: không nhận được tín hiệu thoát: {e}");
    }
    let sample = match args.peek().and_then(|a| a.to_str()) {
        // Dữ liệu mẫu trong bộ nhớ, để chụp giao diện. Không đụng kho thật.
        Some("--sample") => Some(MemoryLibrary::sample()),
        Some("--empty") => Some(MemoryLibrary::empty()),
        Some("--unread") => Some(MemoryLibrary::unread()),
        _ => None,
    };
    if let Some(library) = sample {
        return run(
            Rc::new(library),
            Rc::new(Placeholders),
            (None, None),
            Request::default(),
            None,
            quit,
        );
    }
    let Some(dirs) = dirs::locate() else {
        eprintln!("zbook: không biết thư mục nhà của người dùng");
        return ExitCode::FAILURE;
    };
    if args.peek().is_some_and(|a| a == "--voice-bench") {
        return match zbook::listen::bench(&dirs.data) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Không đo được: {e:#}");
                ExitCode::FAILURE
            }
        };
    }
    let request = Request::from_args(args);
    let instance = match single::claim(&dirs.data, &request) {
        Ok(Claim::Sent) => return ExitCode::SUCCESS,
        Ok(Claim::Owner(instance)) => instance,
        Err(e) => {
            return fatal(
                &format!("{}: {e}", dirs.data.display()),
                &Log::open(&dirs.data),
                quit,
            );
        }
    };
    let log = Arc::new(Log::open(&dirs.data));
    // Kho mở trước giao diện: mở hỏng thì phải nói, không được hiện thư viện trống
    let (backend, events) = match open(dirs.clone(), log.clone()) {
        Ok(opened) => opened,
        Err(e) => {
            log.line(&format!("không mở được kho: {e:#}"));
            // Cửa sổ báo lỗi không nhận file, nên lần mở sau phải tự chạy
            drop(instance);
            return fatal(&format!("{e:#}"), &log, quit);
        }
    };
    let pdf = Rc::new(Pdfium::start(
        &backend.draw_marker(),
        backend.store.clone(),
        backend.blocked.clone(),
        &log,
        backend.clone(),
    ));
    let content = Rc::new(NoteContent::new(
        Rc::new(StoreNotes::new(backend.clone())),
        Rc::new(PdfContent::new(pdf.clone())),
    ));
    let service = Rc::new(StoreLibrary::new(backend.clone(), events).with_covers(pdf.clone()));
    // Thiếu AI thì đọc, tìm và ghi chú vẫn đủ
    let ai = match StoreAi::start(backend.clone(), &dirs, log.clone(), Site::default()) {
        Ok(ai) => Some(Rc::new(ai)),
        Err(e) => {
            log.line(&format!("không chạy được phần AI: {e:#}"));
            None
        }
    };
    let voices = zbook::listen::Site::default();
    let listen = StoreListen::start(backend.clone(), pdf.clone(), &dirs, log.clone(), voices);
    let listen = match listen {
        Ok(listen) => {
            if let Some(ai) = &ai {
                listen.share_card(ai.vram_to_come());
            }
            Some(Rc::new(listen))
        }
        Err(e) => {
            log.line(&format!("không chạy được phần nghe sách: {e:#}"));
            None
        }
    };
    // Khóa giữ tới khi kho đóng xong
    let instance = Rc::new(instance);
    let shown = (
        ai.clone().map(|ai| ai as Rc<dyn AiService>),
        listen.clone().map(|l| l as Rc<dyn ListenService>),
    );
    let code = run(
        service,
        content,
        shown,
        request,
        Some(instance.clone()),
        quit,
    );
    if let Some(listen) = listen {
        listen.close();
    }
    if let Some(ai) = ai {
        ai.close();
    }
    pdf.close();
    backend.close();
    code
}

fn open(
    dirs: Dirs,
    log: Arc<Log>,
) -> Result<(Arc<Backend>, flume::Receiver<zbook_ui::service::AppEvent>)> {
    let worker = WorkerCommand::this_exe().context("không biết file chạy của Zbook")?;
    let trash = Arc::new(OsTrash::new(dirs.data.join("trash")));
    Backend::open(dirs, worker, trash, log)
}

fn run(
    service: Rc<dyn LibraryService>,
    content: Rc<dyn ContentProvider>,
    (ai, listen): Helpers,
    first: Request,
    instance: Option<Rc<Instance>>,
    quit: flume::Receiver<()>,
) -> ExitCode {
    let failed = Rc::new(RefCell::new(None));
    let seen = failed.clone();
    start(quit, move |cx| {
        let requests = instance.map(|instance| {
            let requests = instance.requests().clone();
            cx.on_app_quit(move |_| {
                instance.stop_listening();
                async {}
            })
            .detach();
            requests
        });
        let opened = open_window(cx, move |window, cx| {
            // Bản để chụp ảnh luôn vẽ nút cửa sổ, cho giống Windows
            let window_controls = cfg!(any(windows, feature = "driver"))
                || matches!(
                    window.window_decorations(),
                    gpui::Decorations::Client { .. }
                );
            let options = Options {
                window_controls,
                content,
                ai,
                listen,
            };
            cx.new(|cx| {
                let mut shell = Shell::new(service, options, window, cx);
                shell.open_files(paths(first), window, cx);
                shell
            })
        });
        cx.spawn(async move |cx| {
            let (window, shell) = match opened.await {
                Ok(opened) => opened,
                Err(error) => {
                    seen.replace(Some(error));
                    cx.update(|cx| cx.quit());
                    return;
                }
            };
            if let Some(requests) = requests {
                follow(requests, window, shell, cx).await;
            }
        })
        .detach();
    });
    match failed.take() {
        Some(error) => {
            eprintln!("zbook: không mở được cửa sổ: {error}");
            ExitCode::FAILURE
        }
        None => ExitCode::SUCCESS,
    }
}

/// Lần mở sau của app chuyển yêu cầu sang đây.
async fn follow(
    requests: flume::Receiver<Request>,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    cx: &mut AsyncApp,
) {
    while let Ok(request) = requests.recv_async().await {
        let shown = window.update(cx, |_, window, cx| {
            window.activate_window();
            shell.update(cx, |shell, cx| shell.open_files(paths(request), window, cx));
        });
        if shown.is_err() {
            return;
        }
    }
}

/// Link `zbook://` chờ `NoteView`.
fn paths(request: Request) -> Vec<PathBuf> {
    let links = |a: &String| !a.starts_with("zbook:");
    request
        .open
        .into_iter()
        .filter(links)
        .map(PathBuf::from)
        .collect()
}

/// Cửa sổ chỉ để báo lỗi. Thoát với mã lỗi.
fn fatal(why: &str, log: &Log, quit: flume::Receiver<()>) -> ExitCode {
    eprintln!("zbook: {why}");
    let (why, log) = (why.to_owned(), log.path.display().to_string());
    start(quit, move |cx| {
        open_window(cx, move |window, cx| {
            cx.new(|cx| Fatal::new(&why, &log, window, cx))
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();
    });
    ExitCode::FAILURE
}

/// `quit`: hệ điều hành xin app thoát.
fn start(quit: flume::Receiver<()>, then: impl FnOnce(&mut App) + 'static) {
    gpui_kit::application()
        .with_assets(assets::Assets)
        .run(|cx: &mut App| {
            gpui_kit::init(cx);
            if let Err(error) = assets::load_fonts(cx) {
                // Thiếu font thì GPUI dùng font hệ thống: chữ vẫn đọc được
                eprintln!("zbook: không nạp được font: {error}");
            }
            actions::bind_keys(cx);
            cx.spawn(async move |cx| {
                if quit.recv_async().await.is_ok() {
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            then(cx);
            cx.activate(true);
        });
}

fn open_window<V: Render>(
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<Result<(AnyWindowHandle, Entity<V>)>> {
    let bounds = Bounds::centered(None, size(px(FIRST_SIZE.0), px(FIRST_SIZE.1)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(strings::APP.into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_min_size: Some(window_min()),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("io.github.keishi4work.Zbook".into()),
        ..WindowOptions::default()
    };
    gpui_kit::open_window(options, cx, build)
}
