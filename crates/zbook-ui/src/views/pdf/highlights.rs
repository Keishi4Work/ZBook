//! Highlight của một PDF, chung cho mọi tab đang mở nó.

use super::source::{Highlight, PdfSource};
use crate::actions::ShowError;
use crate::model::Models;
use crate::strings as s;
use gpui::{App, Context, SharedString, Task, Window};
use std::rc::Rc;
use zbook_core::DocId;
use zbook_core::anchor::TextPos;

pub struct Highlights {
    doc: DocId,
    models: Models,
    source: Rc<dyn PdfSource>,
    list: Vec<Highlight>,
    /// Đã xóa trong phiên này, để `Ctrl+Z`.
    removed: Vec<Highlight>,
    /// Đã đọc được danh sách từ kho ít nhất một lần.
    loaded: bool,
    /// Số lệnh ghi đã báo xong, và số đang chờ: để biết danh sách vừa đọc có khớp với màn hình không.
    writes: u64,
    writing: u32,
    /// Danh sách vừa đọc bị bỏ, đọc lại khi ghi xong hết.
    outdated: bool,
}

impl Highlights {
    pub fn new(
        doc: DocId,
        models: Models,
        source: Rc<dyn PdfSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            doc,
            models,
            source,
            list: Vec::new(),
            removed: Vec::new(),
            loaded: false,
            writes: 0,
            writing: 0,
            outdated: false,
        };
        this.load(window, cx);
        this
    }

    /// Đoạn tô sau nằm sau, tức nằm trên.
    pub fn list(&self) -> &[Highlight] {
        &self.list
    }

    pub fn get(&self, id: &str) -> Option<&Highlight> {
        self.list.iter().find(|h| h.id == id)
    }

    /// Đọc lại từ kho: lúc mở, và khi chữ của trang vừa được nhận dạng lại.
    pub fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.writes;
        let task = self.source.highlights(self.doc, cx);
        self.run(
            task,
            move |this, result, window, cx| match result {
                Ok(_) if this.writing > 0 => this.outdated = true,
                Ok(_) if this.writes != before => this.load(window, cx),
                Ok(marks) => {
                    this.list = marks;
                    this.loaded = true;
                }
                Err(error) => this.report(&error.context(s::HIGHLIGHTS_UNREAD), window, cx),
            },
            window,
            cx,
        );
    }

    /// Người dùng vừa xóa hết khỏi kho: `Ctrl+Z` không được trả lại cái nào.
    pub fn cleared(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.list.clear();
        self.removed.clear();
        self.load(window, cx);
        cx.notify();
    }

    /// Lần đọc trước hỏng thì thử lại.
    pub fn load_if_missing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded {
            self.load(window, cx);
        }
    }

    /// `done` chạy khi ghi xong, kèm việc có lưu được không.
    pub fn add(
        &mut self,
        (start, end): (TextPos, TextPos),
        color: u8,
        done: impl FnOnce(bool, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = self.source.add_highlight(self.doc, start, end, color, cx);
        self.write(
            task,
            |this, added, _, cx| {
                let saved = added.is_ok();
                this.list.extend(added);
                done(saved, cx);
            },
            window,
            cx,
        );
    }

    pub fn recolor(
        &mut self,
        id: SharedString,
        color: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = self.source.recolor_highlight(&id, color, cx);
        self.write(
            task,
            move |this, done, _, _| {
                let mark = this.list.iter_mut().find(|h| h.id == id);
                if let (Ok(()), Some(mark)) = (done, mark) {
                    mark.color = color;
                }
            },
            window,
            cx,
        );
    }

    pub fn remove(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.source.remove_highlight(&id, cx);
        self.write(
            task,
            move |this, done, _, _| {
                let at = this.list.iter().position(|h| h.id == id);
                if let (Ok(()), Some(at)) = (done, at) {
                    let mark = this.list.remove(at);
                    this.removed.push(mark);
                }
            },
            window,
            cx,
        );
    }

    /// Trả lại highlight vừa xóa. `false`: không có gì để trả.
    pub fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mark) = self.removed.pop() else {
            return false;
        };
        let restored = self.source.restore_highlight(&mark.id, cx);
        self.write(
            restored,
            |this, done, window, cx| match done {
                Ok(()) => {
                    this.list.push(mark);
                    // Chữ có thể đã được nhận dạng lại từ lúc xóa: hỏi lại kho đoạn này giờ nằm đâu.
                    this.load(window, cx);
                }
                // Để bấm lại được.
                Err(()) => this.removed.push(mark),
            },
            window,
            cx,
        );
        true
    }

    /// Lệnh ghi hỏng thì báo; `done` nhận `Err` và để nguyên màn hình như trước.
    fn write<T: 'static>(
        &mut self,
        task: Task<anyhow::Result<T>>,
        done: impl FnOnce(&mut Self, Result<T, ()>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.writing += 1;
        self.run(
            task,
            |this, result, window, cx| {
                this.writing -= 1;
                this.writes += 1;
                let result = result.map_err(|error| this.report(&error, window, cx));
                done(this, result, window, cx);
                if this.writing == 0 && std::mem::take(&mut this.outdated) {
                    this.load(window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// Chờ một việc của kho.
    fn run<T: 'static>(
        &mut self,
        task: Task<anyhow::Result<T>>,
        done: impl FnOnce(&mut Self, anyhow::Result<T>, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Giữ `this` tới khi xong: đóng tab ngay sau khi tô thì vẫn phải báo được lỗi ghi.
        let this = cx.entity();
        window
            .spawn(cx, async move |cx| {
                let result = task.await;
                this.update_in(cx, |this, window, cx| {
                    done(this, result, window, cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
    }

    fn report(&self, error: &anyhow::Error, window: &mut Window, cx: &mut App) {
        self.models
            .dispatch(ShowError(format!("{error:#}")), window, cx);
    }
}
