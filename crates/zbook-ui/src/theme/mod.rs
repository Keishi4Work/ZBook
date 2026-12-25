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
    Mono,
    MonoDark,
    Wood,
    /// Sáng hoặc Tối, theo hệ điều hành.
    #[default]
    System,
    /// Hai bản của Đơn sắc, theo hệ điều hành.
    MonoSystem,
}

impl ThemeMode {
    pub fn follows_system(self) -> bool {
        matches!(self, Self::System | Self::MonoSystem)
    }

    pub fn is_mono(self) -> bool {
        matches!(self, Self::Mono | Self::MonoDark | Self::MonoSystem)
    }

    /// Theme thật sự hiện ra.
    fn shown(self, system_dark: bool) -> Self {
        match (self, system_dark) {
            (Self::System, false) => Self::Light,
            (Self::System, true) => Self::Dark,
            (Self::MonoSystem, false) => Self::Mono,
            (Self::MonoSystem, true) => Self::MonoDark,
            (mode, _) => mode,
        }
    }
}

pub struct Theme {
    /// Nền tối. Theme Gỗ cũng là nền tối.
    pub dark: bool,
    /// Có chất gỗ (`ui/wood.rs`).
    pub wood: bool,
    /// Theme đang hiện, không bao giờ là một giá trị theo hệ thống.
    pub shown: ThemeMode,
    float: BoxShadow,
    drag: BoxShadow,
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
    fn new(mode: ThemeMode, system_dark: bool) -> Self {
        use tokens::shadow::*;
        let shown = mode.shown(system_dark);
        let (dark, colors, float, drag) = match shown {
            ThemeMode::Light | ThemeMode::System | ThemeMode::MonoSystem => {
                (false, Colors::light(), light_float(), light_drag())
            }
            ThemeMode::Dark => (true, Colors::dark(), dark_float(), dark_drag()),
            ThemeMode::Mono => (false, Colors::mono(), mono_float(), mono_drag()),
            ThemeMode::MonoDark => (
                true,
                Colors::mono_dark(),
                mono_dark_float(),
                mono_dark_drag(),
            ),
            ThemeMode::Wood => (true, Colors::wood(), wood_float(), wood_drag()),
        };
        Self {
            dark,
            wood: shown == ThemeMode::Wood,
            shown,
            float,
            drag,
            colors,
        }
    }

    /// Menu, thẻ, hộp thoại: viền 1 px và bóng.
    pub fn float_shadow(&self) -> Vec<BoxShadow> {
        vec![self.float.clone(), outline(self.border_subtle, 1.0)]
    }

    pub fn drag_shadow(&self) -> Vec<BoxShadow> {
        vec![self.drag.clone(), outline(self.border_subtle, 1.0)]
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
    let system_dark = matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    let next = Theme::new(mode, system_dark);
    let kit_mode = if next.dark {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Hsla) -> f32 {
        let c = gpui::Rgba::from(color);
        let part = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
    }

    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// WCAG AA: chữ và icon mang nghĩa 4,5:1 trên mọi nền, viền ô nhập 3:1.
    #[test]
    fn every_theme_is_readable() {
        for (name, c) in [
            ("sáng", Colors::light()),
            ("tối", Colors::dark()),
            ("đơn sắc sáng", Colors::mono()),
            ("đơn sắc tối", Colors::mono_dark()),
            ("gỗ", Colors::wood()),
        ] {
            let grounds = [c.bg_chrome, c.bg_surface, c.bg_sunken, c.bg_raised];
            let inks = [
                c.text_primary,
                c.text_secondary,
                c.text_tertiary,
                c.accent,
                c.kind_pdf,
                c.kind_note,
                c.success,
                c.warning,
                c.danger,
            ];
            for (i, ink) in inks.into_iter().enumerate() {
                for (j, ground) in grounds.into_iter().enumerate() {
                    let got = contrast(ink, ground);
                    assert!(got >= 4.5, "{name}: chữ {i} trên nền {j} chỉ {got:.2}");
                }
            }
            assert!(contrast(c.text_primary, c.bg_selected) >= 4.5, "{name}");
            assert!(contrast(c.text_secondary, c.bg_selected) >= 4.5, "{name}");
            assert!(contrast(c.accent_on, c.accent) >= 4.5, "{name}");
            assert!(contrast(c.border_control, c.bg_surface) >= 3.0, "{name}");
        }
    }
}
