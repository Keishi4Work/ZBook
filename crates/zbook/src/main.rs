//! Zbook: khởi động, nối dịch vụ với giao diện rồi mở cửa sổ.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use gpui::{
    App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions,
};
use gpui::{px, size};
use std::process::ExitCode;
use std::rc::Rc;
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::views::shell::{Options, Shell, window_min};
use zbook_ui::{actions, assets, strings};

/// Cỡ cửa sổ lần mở đầu tiên.
const FIRST_SIZE: (f32, f32) = (1440.0, 900.0);

fn main() -> ExitCode {
    // Tiến trình con trích chữ và OCR (07 mục 5.1): rẽ trước khi đụng tới giao diện
    if std::env::args().nth(1).as_deref() == Some("--worker") {
        return zbook_ingest::run_worker();
    }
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
    ExitCode::SUCCESS
}

fn open_main(cx: &mut App) {
    // M1: dữ liệu mẫu trong bộ nhớ, tới khi nối `zbook-store`. `--empty` để xem màn lần đầu mở app,
    // `--unread` để xem project chưa đọc trang nào.
    let has = |flag| std::env::args().any(|a| a == flag);
    let library = if has("--empty") {
        MemoryLibrary::empty()
    } else if has("--unread") {
        MemoryLibrary::unread()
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
        let options = Options {
            window_controls,
            ..Options::default()
        };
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

// Nối vào dịch vụ thật khi nó vào main; tới lúc đó chỉ test dùng
#[cfg(test)]
mod library {
    pub mod reading;
}
