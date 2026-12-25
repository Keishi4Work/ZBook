//! Màu, kích thước, chuyển động. View chỉ lấy giá trị từ đây.

pub mod icons;
pub mod metrics;
pub mod tokens;
pub mod tween;

pub use icons::IconName;
pub use tokens::{Colors, TextStep};
pub use tween::Tween;

use gpui::{App, BoxShadow, FontWeight, Global, Hsla, Styled, Window, WindowAppearance, point, px};
use serde::{Deserialize, Serialize};
use std::ops::Deref;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    System,
}

pub struct Theme {
    pub dark: bool,
    pub colors: Colors,
}

impl Global for Theme {}

impl Deref for Theme {
    type Target = Colors;

    fn deref(&self) -> &Colors {
        &self.colors
    }
}

impl Theme {
    fn new(dark: bool) -> Self {
        let colors = if dark {
            Colors::dark()
        } else {
            Colors::light()
        };
        Self { dark, colors }
    }

    /// Menu, thẻ, hộp thoại: viền 1 px và bóng.
    pub fn float_shadow(&self) -> Vec<BoxShadow> {
        let shadow = if self.dark {
            tokens::shadow::dark_float()
        } else {
            tokens::shadow::light_float()
        };
        vec![shadow, outline(self.border_subtle, 1.0)]
    }

    pub fn drag_shadow(&self) -> Vec<BoxShadow> {
        let shadow = if self.dark {
            tokens::shadow::dark_drag()
        } else {
            tokens::shadow::light_drag()
        };
        vec![shadow, outline(self.border_subtle, 1.0)]
    }

    /// Viền focus bàn phím: 2 px màu nhấn, cách 1 px.
    pub fn focus_ring(&self) -> Vec<BoxShadow> {
        vec![outline(self.accent, 3.0), outline(self.bg_surface, 1.0)]
    }

    /// Nền thanh tiến độ và phần chưa đọc: chữ chính ở 12%.
    pub fn track(&self) -> Hsla {
        self.text_primary.opacity(0.12)
    }

    /// Khung chờ nội dung.
    pub fn skeleton(&self) -> Hsla {
        self.text_primary.opacity(0.09)
    }
}

/// Viền trong, không làm lệch bố cục khi dày lên lúc focus.
pub fn inset(color: Hsla, width: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        inset: true,
        ..outline(color, width)
    }]
}

fn outline(color: Hsla, spread: f32) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(spread),
        inset: false,
    }
}

pub fn theme(cx: &App) -> &Theme {
    cx.global::<Theme>()
}

/// Đặt theme theo cài đặt và giao diện của hệ điều hành, rồi đồng bộ sang ô nhập của `gpui-component`.
pub fn apply(mode: ThemeMode, appearance: WindowAppearance, cx: &mut App) {
    let dark = match mode {
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
        ThemeMode::System => matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ),
    };
    let next = Theme::new(dark);
    let kit_mode = if dark {
        gpui_kit::component::ThemeMode::Dark
    } else {
        gpui_kit::component::ThemeMode::Light
    };
    gpui_kit::component::Theme::change(kit_mode, None, cx);
    let kit = gpui_kit::component::Theme::global_mut(cx);
    kit.foreground = next.text_primary;
    kit.muted_foreground = next.text_tertiary;
    kit.background = next.bg_surface;
    kit.caret = next.accent;
    kit.selection = next.accent.opacity(0.25);
    kit.border = next.border_subtle;
    kit.popover = next.bg_raised;
    kit.popover_foreground = next.text_primary;
    kit.font_family = tokens::font::UI.into();
    kit.font_size = px(metrics::REM);
    cx.set_global(next);
    cx.refresh_windows();
}

/// Kiểu chữ và hàng ngang dùng ở mọi view.
pub trait StyledExt: Styled + Sized {
    fn text(self, step: TextStep) -> Self {
        self.text_size(px(step.size))
            .line_height(px(step.line))
            .font_weight(FontWeight(step.weight))
    }

    fn medium(self) -> Self {
        self.font_weight(FontWeight::MEDIUM)
    }

    fn semibold(self) -> Self {
        self.font_weight(FontWeight::SEMIBOLD)
    }

    /// Số cùng bề rộng, cho phần trăm và số trang.
    fn tabular(self) -> Self {
        self.font_features(gpui::FontFeatures(std::sync::Arc::new(vec![(
            "tnum".into(),
            1,
        )])))
    }

    fn h_row(self) -> Self {
        self.flex().flex_row().items_center()
    }

    fn v_stack(self) -> Self {
        self.flex().flex_col()
    }
}

impl<T: Styled> StyledExt for T {}

/// Có bật giảm chuyển động không: mọi thời lượng thành 0.
pub fn still(cx: &App) -> bool {
    cx.reduce_motion()
}

/// Theo dõi giao diện sáng tối của hệ điều hành.
pub fn appearance(window: &Window) -> WindowAppearance {
    window.appearance()
}
