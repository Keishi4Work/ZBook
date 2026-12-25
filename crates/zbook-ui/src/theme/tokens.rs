// @generated bởi `cargo xtask gen-theme`. Không sửa tay: sửa `design/` rồi chạy lại.

use gpui::{BoxShadow, Hsla, point, px, rgba};

/// Màu của một theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub accent: Hsla,
    pub accent_on: Hsla,
    pub accent_soft: Hsla,
    pub bg_chrome: Hsla,
    pub bg_hover: Hsla,
    pub bg_pressed: Hsla,
    pub bg_raised: Hsla,
    pub bg_selected: Hsla,
    pub bg_sunken: Hsla,
    pub bg_surface: Hsla,
    pub border_control: Hsla,
    pub border_subtle: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub hl_blue: Hsla,
    pub hl_green: Hsla,
    pub hl_pink: Hsla,
    pub hl_yellow: Hsla,
    pub kind_note: Hsla,
    pub kind_pdf: Hsla,
    pub match_bg: Hsla,
    pub match_current: Hsla,
    pub match_current_line: Hsla,
    pub paper: Hsla,
    pub paper_text: Hsla,
    pub paper_text_2: Hsla,
    pub read: Hsla,
    pub success: Hsla,
    pub success_soft: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_tertiary: Hsla,
    pub warning: Hsla,
    pub warning_soft: Hsla,
}

impl Colors {
    pub fn dark() -> Self {
        Self {
            accent: rgba(0x8FA6_F5FF).into(),
            accent_on: rgba(0x1314_16FF).into(),
            accent_soft: rgba(0x8FA6_F52E).into(),
            bg_chrome: rgba(0x191A_1CFF).into(),
            bg_hover: rgba(0xFFFF_FF0F).into(),
            bg_pressed: rgba(0xFFFF_FF1C).into(),
            bg_raised: rgba(0x2223_26FF).into(),
            bg_selected: rgba(0x2E33_43FF).into(),
            bg_sunken: rgba(0x0E0F_10FF).into(),
            bg_surface: rgba(0x1314_16FF).into(),
            border_control: rgba(0x6E71_78FF).into(),
            border_subtle: rgba(0x2A2B_2FFF).into(),
            danger: rgba(0xEE8A_82FF).into(),
            danger_soft: rgba(0xEE8A_821F).into(),
            hl_blue: rgba(0xBFDD_F7FF).into(),
            hl_green: rgba(0xBFE8_C5FF).into(),
            hl_pink: rgba(0xF9CA_DBFF).into(),
            hl_yellow: rgba(0xFFE2_8AFF).into(),
            kind_note: rgba(0x6FC2_BEFF).into(),
            kind_pdf: rgba(0xE39A_6CFF).into(),
            match_bg: rgba(0xFFE2_8AFF).into(),
            match_current: rgba(0xFFB9_38FF).into(),
            match_current_line: rgba(0x8F62_00FF).into(),
            paper: rgba(0xFFFF_FFFF).into(),
            paper_text: rgba(0x1F20_23FF).into(),
            paper_text_2: rgba(0x5557_5CFF).into(),
            read: rgba(0x8FA6_F58C).into(),
            success: rgba(0x74C0_8FFF).into(),
            success_soft: rgba(0x74C0_8F1F).into(),
            text_primary: rgba(0xD6D7_DAFF).into(),
            text_secondary: rgba(0xA0A2_A8FF).into(),
            text_tertiary: rgba(0x8E90_97FF).into(),
            warning: rgba(0xDDB9_4FFF).into(),
            warning_soft: rgba(0xDDB9_4F1F).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            accent: rgba(0x3B5B_CCFF).into(),
            accent_on: rgba(0xFFFF_FFFF).into(),
            accent_soft: rgba(0x3B5B_CC1F).into(),
            bg_chrome: rgba(0xF7F7_F5FF).into(),
            bg_hover: rgba(0x1F20_230D).into(),
            bg_pressed: rgba(0x1F20_231A).into(),
            bg_raised: rgba(0xFFFF_FFFF).into(),
            bg_selected: rgba(0xDDE1_EFFF).into(),
            bg_sunken: rgba(0xEFEF_ECFF).into(),
            bg_surface: rgba(0xFFFF_FFFF).into(),
            border_control: rgba(0x8386_8CFF).into(),
            border_subtle: rgba(0xE6E6_E2FF).into(),
            danger: rgba(0xB337_2FFF).into(),
            danger_soft: rgba(0xB337_2F14).into(),
            hl_blue: rgba(0xBFDD_F7FF).into(),
            hl_green: rgba(0xBFE8_C5FF).into(),
            hl_pink: rgba(0xF9CA_DBFF).into(),
            hl_yellow: rgba(0xFFE2_8AFF).into(),
            kind_note: rgba(0x1B74_72FF).into(),
            kind_pdf: rgba(0xA34E_1EFF).into(),
            match_bg: rgba(0xFFE2_8AFF).into(),
            match_current: rgba(0xFFB9_38FF).into(),
            match_current_line: rgba(0x8F62_00FF).into(),
            paper: rgba(0xFFFF_FFFF).into(),
            paper_text: rgba(0x1F20_23FF).into(),
            paper_text_2: rgba(0x5557_5CFF).into(),
            read: rgba(0x3B5B_CC8C).into(),
            success: rgba(0x2A75_48FF).into(),
            success_soft: rgba(0x2A75_4817).into(),
            text_primary: rgba(0x1F20_23FF).into(),
            text_secondary: rgba(0x5C5E_63FF).into(),
            text_tertiary: rgba(0x6769_6FFF).into(),
            warning: rgba(0x8F62_00FF).into(),
            warning_soft: rgba(0x8F62_001A).into(),
        }
    }

    pub fn mono() -> Self {
        Self {
            accent: rgba(0x1111_11FF).into(),
            accent_on: rgba(0xFFFF_FFFF).into(),
            accent_soft: rgba(0x1111_111A).into(),
            bg_chrome: rgba(0xE9E9_E9FF).into(),
            bg_hover: rgba(0x0000_000F).into(),
            bg_pressed: rgba(0x0000_001F).into(),
            bg_raised: rgba(0xFFFF_FFFF).into(),
            bg_selected: rgba(0xCDCD_CDFF).into(),
            bg_sunken: rgba(0xDFDF_DFFF).into(),
            bg_surface: rgba(0xFFFF_FFFF).into(),
            border_control: rgba(0x6E6E_6EFF).into(),
            border_subtle: rgba(0xD2D2_D2FF).into(),
            danger: rgba(0xA32A_22FF).into(),
            danger_soft: rgba(0xA32A_2214).into(),
            hl_blue: rgba(0xBFDD_F7FF).into(),
            hl_green: rgba(0xBFE8_C5FF).into(),
            hl_pink: rgba(0xF9CA_DBFF).into(),
            hl_yellow: rgba(0xFFE2_8AFF).into(),
            kind_note: rgba(0x5959_59FF).into(),
            kind_pdf: rgba(0x1111_11FF).into(),
            match_bg: rgba(0xFFE2_8AFF).into(),
            match_current: rgba(0xFFB9_38FF).into(),
            match_current_line: rgba(0x8F62_00FF).into(),
            paper: rgba(0xFFFF_FFFF).into(),
            paper_text: rgba(0x1F20_23FF).into(),
            paper_text_2: rgba(0x5557_5CFF).into(),
            read: rgba(0x1111_118C).into(),
            success: rgba(0x2E2E_2EFF).into(),
            success_soft: rgba(0x1111_110F).into(),
            text_primary: rgba(0x1111_11FF).into(),
            text_secondary: rgba(0x4444_44FF).into(),
            text_tertiary: rgba(0x5959_59FF).into(),
            warning: rgba(0x5656_56FF).into(),
            warning_soft: rgba(0x1111_111A).into(),
        }
    }

    pub fn mono_dark() -> Self {
        Self {
            accent: rgba(0xF2F2_F2FF).into(),
            accent_on: rgba(0x1111_11FF).into(),
            accent_soft: rgba(0xF2F2_F22E).into(),
            bg_chrome: rgba(0x1D1D_1DFF).into(),
            bg_hover: rgba(0xFFFF_FF12).into(),
            bg_pressed: rgba(0xFFFF_FF21).into(),
            bg_raised: rgba(0x2727_27FF).into(),
            bg_selected: rgba(0x3B3B_3BFF).into(),
            bg_sunken: rgba(0x0A0A_0AFF).into(),
            bg_surface: rgba(0x1212_12FF).into(),
            border_control: rgba(0x7E7E_7EFF).into(),
            border_subtle: rgba(0x3131_31FF).into(),
            danger: rgba(0xF08A_80FF).into(),
            danger_soft: rgba(0xF08A_801F).into(),
            hl_blue: rgba(0xBFDD_F7FF).into(),
            hl_green: rgba(0xBFE8_C5FF).into(),
            hl_pink: rgba(0xF9CA_DBFF).into(),
            hl_yellow: rgba(0xFFE2_8AFF).into(),
            kind_note: rgba(0xA6A6_A6FF).into(),
            kind_pdf: rgba(0xF2F2_F2FF).into(),
            match_bg: rgba(0xFFE2_8AFF).into(),
            match_current: rgba(0xFFB9_38FF).into(),
            match_current_line: rgba(0x8F62_00FF).into(),
            paper: rgba(0xFFFF_FFFF).into(),
            paper_text: rgba(0x1F20_23FF).into(),
            paper_text_2: rgba(0x5557_5CFF).into(),
            read: rgba(0xF2F2_F28C).into(),
            success: rgba(0xDEDE_DEFF).into(),
            success_soft: rgba(0xF2F2_F214).into(),
            text_primary: rgba(0xE8E8_E8FF).into(),
            text_secondary: rgba(0xB4B4_B4FF).into(),
            text_tertiary: rgba(0x9A9A_9AFF).into(),
            warning: rgba(0xB8B8_B8FF).into(),
            warning_soft: rgba(0xF2F2_F21F).into(),
        }
    }

    pub fn wood() -> Self {
        Self {
            accent: rgba(0xDDA9_62FF).into(),
            accent_on: rgba(0x2116_0DFF).into(),
            accent_soft: rgba(0xDDA9_622E).into(),
            bg_chrome: rgba(0x3421_14FF).into(),
            bg_hover: rgba(0xFFE3_BF12).into(),
            bg_pressed: rgba(0xFFE3_BF21).into(),
            bg_raised: rgba(0x3D29_19FF).into(),
            bg_selected: rgba(0x5A3C_25FF).into(),
            bg_sunken: rgba(0x160D_07FF).into(),
            bg_surface: rgba(0x2116_0EFF).into(),
            border_control: rgba(0x9A7E_64FF).into(),
            border_subtle: rgba(0x4A33_22FF).into(),
            danger: rgba(0xF591_7FFF).into(),
            danger_soft: rgba(0xF591_7F1F).into(),
            hl_blue: rgba(0xBFDD_F7FF).into(),
            hl_green: rgba(0xBFE8_C5FF).into(),
            hl_pink: rgba(0xF9CA_DBFF).into(),
            hl_yellow: rgba(0xFFE2_8AFF).into(),
            kind_note: rgba(0xA3C0_93FF).into(),
            kind_pdf: rgba(0xEA94_78FF).into(),
            match_bg: rgba(0xFFE2_8AFF).into(),
            match_current: rgba(0xFFB9_38FF).into(),
            match_current_line: rgba(0x8F62_00FF).into(),
            paper: rgba(0xF6EE_DDFF).into(),
            paper_text: rgba(0x3B32_26FF).into(),
            paper_text_2: rgba(0x5E53_42FF).into(),
            read: rgba(0xDDA9_628C).into(),
            success: rgba(0x9CC6_87FF).into(),
            success_soft: rgba(0x9CC6_871F).into(),
            text_primary: rgba(0xEBDF_CEFF).into(),
            text_secondary: rgba(0xD0BD_A6FF).into(),
            text_tertiary: rgba(0xBCA6_8EFF).into(),
            warning: rgba(0xEBD0_70FF).into(),
            warning_soft: rgba(0xEBD0_701F).into(),
        }
    }
}

/// Màu trang PDF, độc lập với theme của app.
pub mod paper {
    use super::*;
    pub fn dark_bg() -> Hsla {
        rgba(0x1B1C_1FFF).into()
    }
    pub fn dark_hl_blue() -> Hsla {
        rgba(0x434C_55FF).into()
    }
    pub fn dark_hl_green() -> Hsla {
        rgba(0x434F_47FF).into()
    }
    pub fn dark_hl_pink() -> Hsla {
        rgba(0x5347_4DFF).into()
    }
    pub fn dark_hl_yellow() -> Hsla {
        rgba(0x554E_36FF).into()
    }
    pub fn dark_match_bg() -> Hsla {
        rgba(0x554E_36FF).into()
    }
    pub fn dark_text() -> Hsla {
        rgba(0xD0D1_D4FF).into()
    }
    pub fn original_bg() -> Hsla {
        rgba(0xFFFF_FFFF).into()
    }
    pub fn original_text() -> Hsla {
        rgba(0x1F20_23FF).into()
    }
    pub fn soft_bg() -> Hsla {
        rgba(0xF6EE_DDFF).into()
    }
    pub fn soft_text() -> Hsla {
        rgba(0x3B32_26FF).into()
    }
}

pub mod shadow {
    use super::*;
    pub fn dark_drag() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0000_00A6).into(),
            offset: point(px(0.0), px(10.0)),
            blur_radius: px(28.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
    pub fn dark_float() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0000_0080).into(),
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(20.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
    pub fn light_drag() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0000_0029).into(),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(24.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
    pub fn light_float() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0000_001F).into(),
            offset: point(px(0.0), px(4.0)),
            blur_radius: px(16.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
    pub fn mono_drag() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0000_0033).into(),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(24.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
    pub fn mono_float() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0000_0024).into(),
            offset: point(px(0.0), px(4.0)),
            blur_radius: px(16.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
    pub fn mono_dark_drag() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0000_00B8).into(),
            offset: point(px(0.0), px(10.0)),
            blur_radius: px(28.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
    pub fn mono_dark_float() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0000_0099).into(),
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(20.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
    pub fn wood_drag() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0A05_02B8).into(),
            offset: point(px(0.0), px(10.0)),
            blur_radius: px(28.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
    pub fn wood_float() -> BoxShadow {
        BoxShadow {
            color: rgba(0x0A05_0299).into(),
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(20.0),
            spread_radius: px(0.0),
            inset: false,
        }
    }
}

pub mod font {
    pub const CODE: &str = "JetBrains Mono";
    pub const READ: &str = "Source Serif 4";
    pub const UI: &str = "Inter";
}

/// Cỡ chữ, chiều cao dòng, độ đậm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStep {
    pub size: f32,
    pub line: f32,
    pub weight: f32,
}

pub mod text {
    use super::TextStep;
    pub const CODE: TextStep = TextStep {
        size: 14.0,
        line: 22.0,
        weight: 400.0,
    };
    pub const DIALOG_TITLE: TextStep = TextStep {
        size: 15.0,
        line: 22.0,
        weight: 600.0,
    };
    pub const LABEL: TextStep = TextStep {
        size: 12.0,
        line: 16.0,
        weight: 400.0,
    };
    pub const NOTE_BODY: TextStep = TextStep {
        size: 16.0,
        line: 26.0,
        weight: 400.0,
    };
    pub const NOTE_H1: TextStep = TextStep {
        size: 26.0,
        line: 34.0,
        weight: 600.0,
    };
    pub const NOTE_H2: TextStep = TextStep {
        size: 20.0,
        line: 28.0,
        weight: 600.0,
    };
    pub const NOTE_H3: TextStep = TextStep {
        size: 17.0,
        line: 26.0,
        weight: 600.0,
    };
    pub const SMALL: TextStep = TextStep {
        size: 11.0,
        line: 16.0,
        weight: 400.0,
    };
    pub const UI: TextStep = TextStep {
        size: 13.0,
        line: 20.0,
        weight: 400.0,
    };
}

/// Thang khoảng cách.
pub mod space {
    pub const S2: f32 = 2.0;
    pub const S4: f32 = 4.0;
    pub const S6: f32 = 6.0;
    pub const S8: f32 = 8.0;
    pub const S12: f32 = 12.0;
    pub const S16: f32 = 16.0;
    pub const S20: f32 = 20.0;
    pub const S24: f32 = 24.0;
    pub const S32: f32 = 32.0;
}

pub mod radius {
    pub const CARD: f32 = 8.0;
    pub const CONTROL: f32 = 6.0;
    pub const DIALOG: f32 = 12.0;
    pub const ROW: f32 = 4.0;
}

pub mod size {
    pub const AI_CARD: f32 = 360.0;
    pub const BUTTON: f32 = 28.0;
    pub const DIVIDER: f32 = 1.0;
    pub const DIVIDER_HIT: f32 = 9.0;
    pub const HIT_MIN: f32 = 24.0;
    pub const ICON: f32 = 16.0;
    pub const ICON_STROKE: f32 = 1.5;
    pub const INPUT: f32 = 32.0;
    pub const NOTE_COLUMN: f32 = 680.0;
    pub const PANE_MIN: f32 = 360.0;
    pub const ROW: f32 = 28.0;
    pub const SIDEBAR: f32 = 256.0;
    pub const SIDEBAR_MAX: f32 = 400.0;
    pub const SIDEBAR_MIN: f32 = 200.0;
    pub const STATUSBAR: f32 = 26.0;
    pub const TABS: f32 = 34.0;
    pub const TITLEBAR: f32 = 36.0;
    pub const WINDOW_MIN: (f32, f32) = (960.0, 600.0);
}

/// Thời lượng và đường cong `cubic-bezier`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub ms: u64,
    pub curve: [f32; 4],
}

pub mod motion {
    use super::Motion;
    pub const BASE: Motion = Motion {
        ms: 120,
        curve: [0.0, 0.0, 0.2, 1.0],
    };
    pub const FAST: Motion = Motion {
        ms: 80,
        curve: [0.0, 0.0, 1.0, 1.0],
    };
    pub const FLASH_FADE_MS: u64 = 500;
    pub const FLASH_HOLD_MS: u64 = 700;
    pub const LAYOUT: Motion = Motion {
        ms: 200,
        curve: [0.4, 0.0, 0.2, 1.0],
    };
    pub const MOVE: Motion = Motion {
        ms: 160,
        curve: [0.4, 0.0, 0.2, 1.0],
    };
    pub const DRAG_THRESHOLD: f32 = 4.0;
    pub const EDGE_ZONE: f32 = 0.25;
}
