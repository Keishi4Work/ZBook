//! Icon, ảnh gỗ và font đóng gói trong app.

use crate::theme::IconName;
use crate::theme::tokens::size;
use gpui::{App, AssetSource, Result, SharedString};
use std::borrow::Cow;

const PREFIX: &str = "zb/";

/// Ảnh gỗ sinh bởi `design/wood.py`.
pub mod wood {
    pub const PANEL: &str = "zb-wood/panel.webp";
    pub const BEAM: &str = "zb-wood/beam.webp";
    pub const BOARD: &str = "zb-wood/board.webp";
    pub const DESK: &str = "zb-wood/desk.webp";
}

fn wood_image(path: &str) -> Option<&'static [u8]> {
    Some(match path {
        wood::PANEL => include_bytes!("../../../assets/wood/panel.webp"),
        wood::BEAM => include_bytes!("../../../assets/wood/beam.webp"),
        wood::BOARD => include_bytes!("../../../assets/wood/board.webp"),
        wood::DESK => include_bytes!("../../../assets/wood/desk.webp"),
        _ => return None,
    })
}

/// Đường dẫn icon có kèm cỡ, để nét luôn dày 1,5 px dù icon 12 hay 16.
pub fn icon_path(name: IconName, px: f32) -> SharedString {
    format!("{PREFIX}{}/{px}", name.file()).into()
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(image) = wood_image(path) {
            return Ok(Some(Cow::Borrowed(image)));
        }
        let Some(rest) = path.strip_prefix(PREFIX) else {
            // Icon riêng của ô nhập trong gpui-component
            return gpui_kit::assets::Assets.load(path);
        };
        let Some((name, px)) = rest.split_once('/') else {
            return Ok(None);
        };
        let Some(icon) = IconName::ALL.iter().find(|i| i.file() == name) else {
            return Ok(None);
        };
        let px: f32 = px.parse()?;
        // Dưới 12 px nét 1.5 px sẽ bít hết hình, nên thu theo tỉ lệ (hình xem trước bố cục)
        let stroke = size::ICON_STROKE * 24.0 / px.clamp(12.0, 24.0);
        let svg = icon.svg().replacen(
            "stroke-width=\"2\"",
            &format!("stroke-width=\"{stroke}\""),
            1,
        );
        Ok(Some(Cow::Owned(svg.into_bytes())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

macro_rules! font {
    ($file:literal) => {
        include_bytes!(concat!("../../../assets/fonts/", $file)).as_slice()
    };
}

/// Font đọc có đủ chữ Việt, dùng cả cho lời trong công thức.
pub const SERIF: &[u8] = font!("SourceSerif4-Regular.ttf");
pub const SERIF_ITALIC: &[u8] = font!("SourceSerif4-It.ttf");
pub const SERIF_BOLD: &[u8] = font!("SourceSerif4-Semibold.ttf");
pub const SERIF_BOLD_ITALIC: &[u8] = font!("SourceSerif4-SemiboldIt.ttf");

pub fn load_fonts(cx: &App) -> Result<()> {
    let fonts = [
        font!("Inter-Regular.ttf"),
        font!("Inter-Medium.ttf"),
        font!("Inter-SemiBold.ttf"),
        font!("Inter-Italic.ttf"),
        font!("Inter-MediumItalic.ttf"),
        SERIF,
        SERIF_ITALIC,
        SERIF_BOLD,
        SERIF_BOLD_ITALIC,
        font!("JetBrainsMono-Regular.ttf"),
    ];
    cx.text_system().add_fonts(fonts.map(Cow::Borrowed).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_loads_with_a_constant_stroke() {
        for icon in IconName::ALL {
            let load = |px| {
                let bytes = Assets.load(&icon_path(*icon, px)).unwrap().unwrap();
                String::from_utf8(bytes.into_owned()).unwrap()
            };
            assert!(load(12.0).contains("stroke-width=\"3\""), "{icon:?}");
            assert!(load(16.0).contains("stroke-width=\"2.25\""), "{icon:?}");
        }
    }

    #[test]
    fn wood_loads() {
        for path in [wood::PANEL, wood::BEAM, wood::BOARD, wood::DESK] {
            assert_eq!(&Assets.load(path).unwrap().unwrap()[8..12], b"WEBP");
        }
    }
}
