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
    /// Số lệnh ghi đã xong, để biết danh sách vừa đọc có kịp thấy chúng không.
    writes: u64,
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
            writes: 0,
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
                Ok(marks) if this.writes == before => this.list = marks,
                Ok(_) => this.load(window, cx),
                Err(error) => this.report(&error.context(s::HIGHLIGHTS_UNREAD), window, cx),
            },
            window,
            cx,
        );
    }

    /// `done` chạy khi đã lưu xong.
    pub fn add(
        &mut self,
        (start, end): (TextPos, TextPos),
        color: u8,
        done: impl FnOnce(&mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = self.source.add_highlight(self.doc, start, end, color, cx);
        self.write(
            task,
            |this, mark, cx| {
                this.list.push(mark);
                done(cx);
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
        let done = move |this: &mut Self, (), _: &mut App| {
            if let Some(mark) = this.list.iter_mut().find(|h| h.id == id) {
                mark.color = color;
            }
        };
        self.write(task, done, window, cx);
    }

    pub fn remove(&mut self, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let task = self.source.remove_highlight(&id, cx);
        let done = move |this: &mut Self, (), _: &mut App| {
            if let Some(at) = this.list.iter().position(|h| h.id == id) {
                let mark = this.list.remove(at);
                this.removed.push(mark);
            }
        };
        self.write(task, done, window, cx);
    }

    /// Trả lại highlight vừa xóa. `false`: không có gì để trả.
    pub fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mark) = self.removed.pop() else {
            return false;
        };
        let restored = self.source.restore_highlight(&mark.id, cx);
        self.run(
            restored,
            |this, result, window, cx| {
                this.writes += 1;
                match result {
                    Ok(()) => this.list.push(mark),
                    Err(error) => {
                        // Để bấm lại được.
                        this.removed.push(mark);
                        this.report(&error, window, cx);
                    }
                }
            },
            window,
            cx,
        );
        true
    }

    /// Lệnh ghi hỏng thì báo và để nguyên màn hình như trước.
    fn write<T: 'static>(
        &mut self,
        task: Task<anyhow::Result<T>>,
        done: impl FnOnce(&mut Self, T, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run(
            task,
            |this, result, window, cx| {
                this.writes += 1;
                match result {
                    Ok(value) => done(this, value, cx),
                    Err(error) => this.report(&error, window, cx),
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
