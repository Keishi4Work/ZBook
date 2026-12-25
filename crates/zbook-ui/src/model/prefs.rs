use crate::service::{LibraryService, PaperTheme, Settings};
use crate::theme::{self, ThemeMode, metrics};
use crate::views::settings::Section;
use gpui::{Context, EventEmitter, WindowAppearance};
use std::rc::Rc;

/// Cài đặt, áp dụng ngay và tự lưu.
pub struct Prefs {
    pub settings: Settings,
    pub appearance: WindowAppearance,
    /// Mục Cài đặt mở lần trước.
    pub section: Section,
    service: Rc<dyn LibraryService>,
}

/// Cài đặt chưa ghi được xuống đĩa.
pub struct SaveFailed(pub String);

impl EventEmitter<SaveFailed> for Prefs {}

impl Prefs {
    pub fn new(
        settings: Settings,
        appearance: WindowAppearance,
        service: Rc<dyn LibraryService>,
        cx: &mut Context<Self>,
    ) -> Self {
        theme::apply(settings.theme, appearance, cx);
        Self {
            settings,
            appearance,
            section: Section::default(),
            service,
        }
    }

    pub fn update_settings(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        f(&mut self.settings);
        self.settings.note_size = self
            .settings
            .note_size
            .clamp(metrics::NOTE_SIZE.0, metrics::NOTE_SIZE.1);
        if before == self.settings {
            return;
        }
        if before.theme != self.settings.theme {
            theme::apply(self.settings.theme, self.appearance, cx);
        }
        let save = self.service.save_settings(self.settings.clone(), cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = save.await {
                this.update(cx, |_, cx| cx.emit(SaveFailed(error.to_string())))
                    .ok();
            }
        })
        .detach();
        cx.notify();
    }

    pub fn set_appearance(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        if self.appearance != appearance {
            self.appearance = appearance;
            theme::apply(self.settings.theme, appearance, cx);
            cx.notify();
        }
    }

    /// Lệnh "Đổi giao diện sáng hoặc tối": theo màu đang thấy, kể cả khi đang theo hệ thống. Đơn sắc thì vẫn là
    /// Đơn sắc; Gỗ chỉ có bản tối nên sang Sáng.
    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let next = match (self.settings.theme.is_mono(), theme::theme(cx).dark) {
            (true, true) => ThemeMode::Mono,
            (true, false) => ThemeMode::MonoDark,
            (false, true) => ThemeMode::Light,
            (false, false) => ThemeMode::Dark,
        };
        self.update_settings(cx, |s| s.theme = next);
    }

    /// Màu trang cho PDF mở lần đầu. Chưa chọn gì thì theo theme; Gỗ đi với giấy dịu.
    pub fn paper(&self, dark: bool) -> PaperTheme {
        self.settings.paper.unwrap_or(match self.settings.theme {
            ThemeMode::Wood => PaperTheme::Soft,
            _ if dark => PaperTheme::Dark,
            _ => PaperTheme::Original,
        })
    }
}
