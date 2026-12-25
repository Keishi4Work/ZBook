//! Những thứ app cần mà không đóng kèm: hiện chỉ có Tesseract.

use crate::service::{LibraryService, OcrSetup, OcrState};
use crate::theme::metrics;
use gpui::{ClipboardItem, Context, Task};
use std::rc::Rc;
use std::time::Duration;

pub struct Setup {
    pub ocr: OcrSetup,
    /// Vừa chép lệnh cài.
    pub copied: bool,
    checking: Option<Task<()>>,
    copying: Option<Task<()>>,
    service: Rc<dyn LibraryService>,
}

impl Setup {
    pub fn new(service: Rc<dyn LibraryService>) -> Self {
        Self {
            ocr: OcrSetup::default(),
            copied: false,
            checking: None,
            copying: None,
            service,
        }
    }

    pub fn ocr_ready(&self) -> bool {
        self.ocr.state == OcrState::Ready
    }

    /// Đã xem và biết là thiếu, không phải đang chờ xem.
    pub fn ocr_missing(&self) -> bool {
        !matches!(self.ocr.state, OcrState::Ready | OcrState::Checking)
    }

    pub fn is_checking(&self) -> bool {
        self.checking.is_some()
    }

    /// Xem lại máy đã đủ chưa. Vừa cài xong thì việc nhận dạng đang dừng chạy tiếp, không cần mở lại app.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        if self.is_checking() {
            return;
        }
        let check = self.service.check_ocr(cx);
        self.checking = Some(cx.spawn(async move |this, cx| {
            let found = check.await;
            this.update(cx, |this, cx| {
                this.checking = None;
                let was_missing = this.ocr_missing();
                this.ocr = found;
                if was_missing && this.ocr_ready() {
                    this.service.retry_jobs();
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Chép lệnh cài để dán vào Terminal.
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(command) = &self.ocr.install else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(command.to_string()));
        self.copied = true;
        self.copying = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(metrics::COPIED_MS))
                .await;
            this.update(cx, |this, cx| {
                this.copied = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}
