//! Phần AI ở giao diện: bật hay tắt, có model chưa, đang chạy ra sao.

use crate::ai::{AiInfo, AiService, AiState};
use crate::strings as s;
use anyhow::Result;
use gpui::{Context, PathPromptOptions, SharedString, Task};
use std::path::PathBuf;
use std::rc::Rc;

/// `service` là `None` khi app chạy không có phần AI.
pub struct Ai {
    service: Option<Rc<dyn AiService>>,
    info: AiInfo,
    /// Vì sao file model vừa chọn không dùng được.
    problem: Option<SharedString>,
    _watch: Option<Task<()>>,
}

impl Ai {
    pub fn new(service: Option<Rc<dyn AiService>>, cx: &mut Context<Self>) -> Self {
        let changes = service.as_ref().and_then(|s| s.changes());
        let watch = changes.map(|changes| {
            cx.spawn(async move |this, cx| {
                while changes.recv_async().await.is_ok() {
                    // Nhiều thay đổi dồn lại thì chỉ đọc bản mới nhất
                    while changes.try_recv().is_ok() {}
                    let read = |this: &mut Self, cx: &mut Context<Self>| this.refresh(cx);
                    if this.update(cx, read).is_err() {
                        return;
                    }
                }
            })
        });
        Self {
            info: service.as_ref().map(|s| s.info()).unwrap_or_default(),
            service,
            problem: None,
            _watch: watch,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let info = self.service.as_ref().map(|s| s.info());
        let info = info.unwrap_or_default();
        if info != self.info {
            self.info = info;
            cx.notify();
        }
    }

    pub fn info(&self) -> &AiInfo {
        &self.info
    }

    pub fn service(&self) -> Option<Rc<dyn AiService>> {
        self.service.clone()
    }

    pub fn problem(&self) -> Option<&SharedString> {
        self.problem.as_ref()
    }

    /// Hộp chọn file của hệ điều hành, rồi [`Self::use_model`].
    pub fn pick_model(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(s::PICK_MODEL.into()),
        });
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.use_model(path, cx);
                    }
                }
                Ok(Err(error)) => this.report(Some(error.to_string()), cx),
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    pub fn use_model(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(service) = self.service() else {
            return;
        };
        let checked = service.choose_model(path, cx);
        self.settle(checked, cx);
    }

    /// Đợi đổi model xong, hỏng thì nói vì sao.
    fn settle(&mut self, checked: Task<Result<()>>, cx: &mut Context<Self>) {
        self.report(None, cx);
        cx.spawn(async move |this, cx| {
            let failed = checked.await.err().map(|error| error.to_string());
            this.update(cx, |this, cx| {
                this.refresh(cx);
                this.report(failed, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Tải, hoặc tải tiếp.
    pub fn download(&mut self, id: &str, cx: &mut Context<Self>) {
        self.download_to(id, None, cx);
    }

    fn download_to(&mut self, id: &str, to: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(service) = &self.service {
            service.download(id, to);
            self.refresh(cx);
        }
    }

    /// Hỏi thư mục rồi tải vào đó.
    pub fn download_elsewhere(&mut self, id: &str, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(s::PICK_FOLDER.into()),
        });
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            this.update(cx, |this, cx| match picked {
                Ok(Ok(Some(paths))) => this.download_to(&id, paths.into_iter().next(), cx),
                Ok(Err(error)) => this.report(Some(error.to_string()), cx),
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    pub fn pause_download(&mut self, cx: &mut Context<Self>) {
        if let Some(service) = &self.service {
            service.pause_download();
            self.refresh(cx);
        }
    }

    pub fn drop_download(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(service) = &self.service {
            service.drop_download(id);
            self.refresh(cx);
        }
    }

    /// Đổi sang model đã có file trên máy.
    pub fn switch_model(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(service) = self.service() {
            let done = service.use_model(id, cx);
            self.settle(done, cx);
        }
    }

    pub fn remove_model(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(service) = self.service() {
            let done = service.remove_model(id, cx);
            self.settle(done, cx);
        }
    }

    pub fn restart(&mut self, cx: &mut Context<Self>) {
        if let Some(service) = &self.service {
            service.restart();
            self.refresh(cx);
        }
    }

    /// Tắt thì model rời bộ nhớ GPU ngay; file và lựa chọn vẫn giữ.
    pub fn set_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(service) = &self.service {
            service.set_enabled(on);
            self.refresh(cx);
        }
    }

    pub fn set_preload(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(service) = &self.service {
            service.set_preload(on);
            self.refresh(cx);
        }
    }

    pub fn set_active(&self, active: bool) {
        if let Some(service) = &self.service {
            service.set_active(active);
        }
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        if let Some(service) = &self.service {
            service.retry();
            self.refresh(cx);
        }
    }

    fn report(&mut self, problem: Option<String>, cx: &mut Context<Self>) {
        self.problem = problem.map(Into::into);
        cx.notify();
    }

    /// Hiện nút AI hay không. Chưa có model thì vẫn hiện, bấm vào sẽ được chỉ cách thêm.
    pub fn shown(&self) -> bool {
        self.service.is_some() && !matches!(self.info.state, AiState::Off | AiState::NoRuntime)
    }
}
