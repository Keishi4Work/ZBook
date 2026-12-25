//! Máy đã sẵn sàng nhận dạng chữ chưa, và lệnh cài phần còn thiếu.

use zbook_ingest::{OcrError, Tesseract};
use zbook_platform::install;
use zbook_ui::service::{OcrSetup, OcrState};
use zbook_ui::strings;

pub fn check() -> OcrSetup {
    let state = match Tesseract::locate() {
        // Người dùng tự trỏ tới một chỗ sai: cài thêm không giúp gì
        Err(OcrError::Unavailable(why)) if std::env::var_os("ZBOOK_TESSERACT").is_some() => {
            OcrState::Broken(strings::sentence(&why).into())
        }
        Err(_) => OcrState::Missing,
        Ok(tesseract) => match tesseract.missing_langs() {
            Ok(langs) if langs.is_empty() => OcrState::Ready,
            Ok(langs) => {
                let names = langs.into_iter().map(|l| strings::ocr_lang(l).into());
                OcrState::NoLanguage(names.collect())
            }
            Err(e) => OcrState::Broken(strings::sentence(&e.to_string()).into()),
        },
    };
    OcrSetup {
        state,
        install: install::tesseract().map(Into::into),
    }
}
