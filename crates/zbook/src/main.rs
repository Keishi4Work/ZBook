//! Zbook: khởi động, nối dịch vụ với giao diện rồi mở cửa sổ.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod pdf;

use gpui::{
    App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions,
};
use gpui::{px, size};
use std::rc::Rc;
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::views::pdf::PdfContent;
use zbook_ui::views::shell::{Options, Shell, window_min};
use zbook_ui::{actions, assets, strings};

/// Cỡ cửa sổ lần mở đầu tiên.
const FIRST_SIZE: (f32, f32) = (1440.0, 900.0);

fn main() {
    gpui_kit::application()
        .with_assets(assets::Assets)
        .run(|cx: &mut App| {
            gpui_kit::init(cx);
            if let Err(error) = assets::load_fonts(cx) {
                // Thiếu font thì GPUI dùng font hệ thống: chữ vẫn đọc được
                eprintln!("zbook: không nạp được font: {error}");
            }
            actions::bind_keys(cx);
            open_main(cx);
            cx.activate(true);
        });
}

fn open_main(cx: &mut App) {
    // M1: dữ liệu mẫu trong bộ nhớ, tới khi nối `zbook-store`. `--empty` để xem màn lần đầu mở app.
    let library = if std::env::args().any(|a| a == "--empty") {
        MemoryLibrary::empty()
    } else {
        MemoryLibrary::sample()
    };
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
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        // Bản để chụp ảnh luôn vẽ nút cửa sổ, cho giống Windows
        let window_controls = cfg!(any(windows, feature = "driver"))
            || matches!(
                window.window_decorations(),
                gpui::Decorations::Client { .. }
            );
        let mut options = Options {
            window_controls,
            ..Options::default()
        };
        // Không dựng được luồng vẽ thì vẫn mở app với khung chờ.
        match pdf::Pdfium::start(&std::env::temp_dir().join("zbook-pdf-render.mark"), None) {
            Ok(source) => options.content = Rc::new(PdfContent::new(Rc::new(source))),
            Err(error) => eprintln!("zbook: không mở được luồng vẽ PDF: {error}"),
        }
        cx.new(|cx| Shell::new(Rc::new(library), options, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(error) = opened.await {
            eprintln!("zbook: không mở được cửa sổ: {error}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}
