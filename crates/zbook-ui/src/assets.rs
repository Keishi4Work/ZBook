//! Icon và font đóng gói trong app.

use crate::theme::IconName;
use crate::theme::tokens::size;
use gpui::{App, AssetSource, Result, SharedString};
use std::borrow::Cow;

const PREFIX: &str = "zb/";

/// Đường dẫn icon có kèm cỡ, để nét luôn dày 1,5 px dù icon 12 hay 16.
pub fn icon_path(name: IconName, px: f32) -> SharedString {
    format!("{PREFIX}{}/{px}", name.file()).into()
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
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

macro_rules! fonts {
    ($($file:literal),* $(,)?) => {
        [$(Cow::Borrowed(include_bytes!(concat!("../../../assets/fonts/", $file)).as_slice())),*]
    };
}

pub fn load_fonts(cx: &App) -> Result<()> {
    cx.text_system().add_fonts(
        fonts![
            "Inter-Regular.ttf",
            "Inter-Medium.ttf",
            "Inter-SemiBold.ttf",
            "Inter-Italic.ttf",
            "Inter-MediumItalic.ttf",
            "SourceSerif4-Regular.ttf",
            "SourceSerif4-It.ttf",
            "SourceSerif4-Semibold.ttf",
            "SourceSerif4-SemiboldIt.ttf",
            "JetBrainsMono-Regular.ttf",
        ]
        .into(),
    )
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
}
