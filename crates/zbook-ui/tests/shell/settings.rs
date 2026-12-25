use crate::harness::*;
use gpui::TestAppContext;
use zbook_ui::actions::*;
use zbook_ui::fake::MemoryLibrary;
use zbook_ui::service::Settings;
use zbook_ui::theme::{ThemeMode, theme};

fn dark(app: &Zbook, cx: &mut TestAppContext) -> bool {
    app.on(cx, |_, cx| theme(cx).dark)
}

fn saved(app: &Zbook, cx: &mut TestAppContext) -> Settings {
    app.on(cx, |_, cx| {
        app.shell.read(cx).models.prefs.read(cx).settings.clone()
    })
}

#[gpui::test]
fn the_theme_changes_at_once_and_is_saved(cx: &mut TestAppContext) {
    let app = Zbook::home(cx);
    assert!(!dark(&app, cx));
    let before = app.on(cx, |_, cx| theme(cx).bg_surface);
    app.act(ToggleTheme, cx);
    assert!(dark(&app, cx));
    assert_ne!(app.on(cx, |_, cx| theme(cx).bg_surface), before);
    assert_eq!(saved(&app, cx).theme, ThemeMode::Dark);
    assert!(app.service.calls().iter().any(|c| c == "save_settings"));
    app.act(ToggleTheme, cx);
    assert!(!dark(&app, cx));
}

#[gpui::test]
fn every_theme_can_be_picked(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    use zbook_ui::service::PaperTheme;
    let app = Zbook::home(cx);
    app.act(OpenSettings, cx);
    let mut seen = Vec::new();
    for (id, mode, is_dark, paper) in [
        ("theme-light", ThemeMode::Light, false, PaperTheme::Original),
        ("theme-dark", ThemeMode::Dark, true, PaperTheme::Dark),
        ("theme-mono", ThemeMode::Mono, false, PaperTheme::Original),
        (
            "theme-mono-dark",
            ThemeMode::MonoDark,
            true,
            PaperTheme::Dark,
        ),
        ("theme-wood", ThemeMode::Wood, true, PaperTheme::Soft),
    ] {
        app.on(cx, |window, cx| window.click(id, cx));
        app.settle(cx);
        assert_eq!(saved(&app, cx).theme, mode);
        assert_eq!(dark(&app, cx), is_dark);
        app.on(cx, |_, cx| {
            let prefs = app.shell.read(cx).models.prefs.read(cx);
            assert_eq!(prefs.paper(is_dark), paper);
            assert_eq!(theme(cx).wood, mode == ThemeMode::Wood);
            seen.push(theme(cx).bg_chrome);
        });
    }
    for (i, color) in seen.iter().enumerate() {
        assert!(!seen[..i].contains(color), "hai theme trùng màu khung");
    }
    // Công tắc "Theo hệ thống": bật thì theo máy (test: sáng), tắt thì giữ theme đang thấy.
    app.on(cx, |window, cx| window.click("theme-system", cx));
    app.settle(cx);
    assert_eq!(saved(&app, cx).theme, ThemeMode::System);
    assert!(!dark(&app, cx));
    app.on(cx, |window, cx| window.click("theme-system", cx));
    app.settle(cx);
    assert_eq!(saved(&app, cx).theme, ThemeMode::Light);
}

#[gpui::test]
fn mono_follows_the_system_and_stays_mono(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let app = Zbook::home(cx);
    app.act(OpenSettings, cx);
    app.on(cx, |window, cx| window.click("theme-mono-dark", cx));
    app.settle(cx);
    app.on(cx, |window, cx| window.click("theme-system", cx));
    app.settle(cx);
    assert_eq!(saved(&app, cx).theme, ThemeMode::MonoSystem);
    // Máy trong test đang ở chế độ sáng
    let shown = |cx: &mut TestAppContext| app.on(cx, |_, cx| theme(cx).shown);
    assert_eq!(shown(cx), ThemeMode::Mono);
    app.press("escape", cx);
    app.act(ToggleTheme, cx);
    assert_eq!(shown(cx), ThemeMode::MonoDark);
    app.act(ToggleTheme, cx);
    assert_eq!(shown(cx), ThemeMode::Mono);
}

#[gpui::test]
fn saved_settings_apply_on_start(cx: &mut TestAppContext) {
    let library = MemoryLibrary::sample().with_settings(Settings {
        theme: ThemeMode::Dark,
        sidebar_open: false,
        ..Settings::default()
    });
    let app = Zbook::with(library, (1440.0, 900.0), cx);
    assert!(dark(&app, cx));
    app.act(ContinueReading, cx);
    assert_eq!(f32::from(app.pane(0, cx).left()), 0.0);
}

#[gpui::test]
fn settings_are_clicked(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt;
    let app = Zbook::home(cx);
    app.act(OpenSettings, cx);
    app.on(cx, |window, cx| window.click("theme-dark", cx));
    app.settle(cx);
    assert!(dark(&app, cx));
    app.on(cx, |window, cx| window.click("note-bigger", cx));
    app.settle(cx);
    assert_eq!(saved(&app, cx).note_size, 17);
    app.press("escape", cx);
    assert_eq!(app.on(cx, |_, cx| app.shell.read(cx).popup_kind()), None);
}
