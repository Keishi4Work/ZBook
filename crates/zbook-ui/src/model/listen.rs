//! Nghe sách: đang nghe cuốn nào, tới đâu, và gói giọng đọc đã tải chưa.

use super::{Ai, Layout};
use crate::ai::AiState;
use crate::listen::{
    Command, Exporting, Job, Kit, ListenService, Paint, Report, Step, Talk, Target, View,
    VoiceInfo, VoiceState, cast,
};
use anyhow::Result;
use gpui::{App, Context, Entity, EventEmitter, Task};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use zbook_core::reading::ReadEvent;
use zbook_core::workspace::TabKind;
use zbook_core::{DocId, PageIx};

/// Một cuốn đang mở để nghe hoặc để xuất.
struct Book {
    doc: DocId,
    talk: Arc<dyn Talk + Send + Sync>,
    view: Rc<View>,
    /// Số trang đã nghe đã báo cho tiến độ đọc.
    told: usize,
    /// Đóng trình nghe nhưng việc xuất còn chạy.
    hidden: bool,
    /// Hộp xuất của sách này đang mở.
    dialog: bool,
    /// Trang và ký tự của lần bấm nghe gần nhất.
    from: (PageIx, u32),
    _watch: Task<()>,
}

impl Book {
    fn exporting(&self) -> bool {
        matches!(self.view.export, Some(Exporting::Working(_)))
    }
}

/// Việc xuất vừa xong hoặc vừa hỏng.
pub struct Exported {
    pub doc: DocId,
    pub result: Result<Report, String>,
}

impl EventEmitter<Exported> for Listen {}

/// `service` là `None` khi app chạy không có phần nghe sách.
pub struct Listen {
    service: Option<Rc<dyn ListenService>>,
    info: VoiceInfo,
    books: Vec<Book>,
    /// Thẻ AI vừa mở đã làm tiếng tạm dừng: đóng thẻ thì nghe tiếp.
    held: bool,
    ai_busy: bool,
    hungry: bool,
    heard: Vec<ReadEvent>,
    /// Số byte tiếng đã tạo của mọi cuốn. `None`: chưa đếm.
    space: Option<u64>,
    counting: Option<Task<()>>,
    problem: Option<String>,
    _watch: Option<Task<()>>,
}

impl Listen {
    pub fn new(
        service: Option<Rc<dyn ListenService>>,
        ai: &Entity<Ai>,
        layout: &Entity<Layout>,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = service.as_ref().and_then(|s| s.changes());
        let watch = changes.map(|changes| {
            cx.spawn(async move |this, cx| {
                while changes.recv_async().await.is_ok() {
                    let read = |this: &mut Self, cx: &mut Context<Self>| this.refresh(cx);
                    if this.update(cx, read).is_err() {
                        return;
                    }
                }
            })
        });
        cx.observe(ai, |this, ai, cx| {
            let busy = matches!(ai.read(cx).info().state, AiState::Starting | AiState::Busy);
            if std::mem::replace(&mut this.ai_busy, busy) != busy {
                this.tell_all(&Command::Yield(busy));
            }
        })
        .detach();
        cx.observe(layout, |this, layout, cx| {
            let saved = layout.read(cx);
            let open = |doc| {
                let kind = TabKind::Pdf(doc);
                saved
                    .panes()
                    .iter()
                    .any(|p| p.tabs.iter().any(|t| t.kind == kind))
            };
            // Đóng tab cuối cùng của sách thì không còn chỗ nào để bấm dừng
            let gone: Vec<_> = (this.books.iter())
                .filter(|b| !b.hidden && !open(b.doc))
                .map(|b| b.doc)
                .collect();
            for doc in gone {
                this.close(doc, cx);
            }
        })
        .detach();
        Self {
            info: service.as_ref().map(|s| s.info()).unwrap_or_default(),
            service,
            books: Vec::new(),
            held: false,
            ai_busy: false,
            hungry: false,
            heard: Vec::new(),
            space: None,
            counting: None,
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

    pub fn info(&self) -> &VoiceInfo {
        &self.info
    }

    /// Có gì để hiện không. Chưa tải giọng thì vẫn hiện, bấm vào sẽ được chỉ cách tải.
    pub fn shown(&self) -> bool {
        self.service.is_some() && self.info.state != VoiceState::NoRuntime
    }

    pub fn has_service(&self) -> bool {
        self.service.is_some()
    }

    pub fn ready(&self) -> bool {
        self.service.is_some() && self.info.state == VoiceState::Ready
    }

    fn book(&self, doc: DocId) -> Option<&Book> {
        self.books.iter().find(|b| b.doc == doc)
    }

    /// Sách đang có trình nghe mở.
    pub fn current(&self) -> Option<(DocId, &View)> {
        let book = self.books.iter().find(|b| !b.hidden)?;
        Some((book.doc, &book.view))
    }

    /// Trình nghe của sách này, khi nó đang mở.
    pub fn view(&self, doc: DocId) -> Option<Rc<View>> {
        let book = self.book(doc).filter(|b| !b.hidden)?;
        Some(book.view.clone())
    }

    /// Các sách đang xuất, và đã xong bao nhiêu phần.
    pub fn exports(&self) -> Vec<(DocId, f32)> {
        let part = |b: &Book| match &b.view.export {
            Some(Exporting::Working(step)) => Some((b.doc, export_part(step))),
            _ => None,
        };
        self.books.iter().filter_map(part).collect()
    }

    pub fn export_of(&self, doc: DocId) -> Option<&Exporting> {
        self.book(doc)?.view.export.as_ref()
    }

    fn tell_all(&self, command: &Command) {
        for book in &self.books {
            book.talk.send(command.clone());
        }
    }

    /// Mở sách, hoặc lấy lại sách đang mở. Lần trước mở không được thì thử lại.
    fn open(&mut self, doc: DocId, cx: &mut Context<Self>) -> Option<usize> {
        let (mut hidden, mut dialog, mut from) = (true, false, (PageIx(0), 0));
        if let Some(at) = self.books.iter().position(|b| b.doc == doc) {
            if !self.books[at].view.dead {
                return Some(at);
            }
            let old = self.books.remove(at);
            (hidden, dialog, from) = (old.hidden, old.dialog, old.from);
        }
        let talk = self.service.as_ref()?.open(doc);
        let changes = talk.changes();
        let watch = cx.spawn(async move |this, cx| {
            while changes.recv_async().await.is_ok() {
                let look = |this: &mut Self, cx: &mut Context<Self>| this.look(doc, cx);
                if this.update(cx, look).is_err() {
                    return;
                }
            }
        });
        if self.ai_busy {
            talk.send(Command::Yield(true));
        }
        self.books.push(Book {
            doc,
            view: Rc::new(talk.view()),
            talk,
            told: 0,
            hidden,
            dialog,
            from,
            _watch: watch,
        });
        Some(self.books.len() - 1)
    }

    /// Trạng thái của một cuốn vừa đổi.
    fn look(&mut self, doc: DocId, cx: &mut Context<Self>) {
        let Some(at) = self.books.iter().position(|b| b.doc == doc) else {
            return;
        };
        let book = &mut self.books[at];
        let was = book.exporting();
        book.view = Rc::new(book.talk.view());
        for page in &book.view.heard[book.told.min(book.view.heard.len())..] {
            self.heard.push(ReadEvent::PageHeard {
                doc,
                page: PageIx(*page),
            });
        }
        book.told = book.view.heard.len();
        let result = match &book.view.export {
            Some(Exporting::Done(report)) if was => Some(Ok(report.clone())),
            Some(Exporting::Failed(why)) if was => Some(Err(why.clone())),
            _ => None,
        };
        if book.hidden && !book.dialog && !book.exporting() {
            self.books.remove(at);
        }
        if let Some(result) = result {
            self.space = None;
            cx.emit(Exported { doc, result });
        }
        self.ration();
        cx.notify();
    }

    /// Báo việc nền nhường máy khi phần sẵn có sắp hết.
    fn ration(&mut self) {
        let hungry = self.current().is_some_and(|(_, v)| v.hungry);
        if std::mem::replace(&mut self.hungry, hungry) != hungry
            && let Some(service) = &self.service
        {
            service.set_hungry(hungry);
        }
    }

    /// Nghe từ ký tự này của trang này. Mỗi lúc chỉ một cuốn phát tiếng.
    pub fn listen(&mut self, doc: DocId, page: PageIx, char: u32, cx: &mut Context<Self>) {
        if !self.ready() {
            return;
        }
        let others: Vec<_> = (self.books.iter())
            .filter(|b| b.doc != doc && !b.hidden)
            .map(|b| b.doc)
            .collect();
        for other in others {
            self.close(other, cx);
        }
        let Some(at) = self.open(doc, cx) else {
            return;
        };
        let book = &mut self.books[at];
        book.hidden = false;
        book.from = (page, char);
        let page = page.0;
        book.talk.send(Command::Listen { page, char });
        self.held = false;
        if let Some(service) = &self.service {
            // Hai thứ cùng nói thì không nghe được thứ nào
            service.sample(None);
        }
        cx.notify();
    }

    fn send(&mut self, command: Command) {
        if let Some(book) = self.books.iter().find(|b| !b.hidden) {
            book.talk.send(command);
        }
    }

    /// Nút phát.
    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.held = false;
        let Some(book) = self.books.iter().find(|b| !b.hidden) else {
            return;
        };
        if book.view.dead {
            let (doc, (page, char)) = (book.doc, book.from);
            return self.listen(doc, page, char, cx);
        }
        let on = book.view.wanted;
        self.send(if on { Command::Pause } else { Command::Play });
    }

    pub fn play_anyway(&mut self) {
        self.send(Command::PlayAnyway);
    }

    pub fn skip(&mut self, by: i32) {
        self.send(Command::Skip(by));
    }

    /// Thẻ AI của sách đang nghe mở ra (`true`) hoặc đóng lại.
    pub fn hold(&mut self, doc: DocId, on: bool) {
        let now = self
            .current()
            .filter(|(d, _)| *d == doc)
            .map(|(_, v)| v.wanted);
        match (on, now) {
            (true, Some(true)) => {
                self.held = true;
                self.send(Command::Pause);
            }
            (false, Some(_)) if std::mem::take(&mut self.held) => self.send(Command::Play),
            _ => {}
        }
    }

    /// Đóng trình nghe. Đang xuất thì việc xuất chạy tiếp.
    pub fn close(&mut self, doc: DocId, cx: &mut Context<Self>) {
        let Some(at) = self.books.iter().position(|b| b.doc == doc) else {
            return;
        };
        if self.books[at].exporting() {
            self.books[at].hidden = true;
            self.books[at].talk.send(Command::Pause);
        } else {
            self.books.remove(at);
        }
        self.held = false;
        self.space = None;
        self.ration();
        cx.notify();
    }

    /// Bìa để ghi vào file xuất.
    pub fn cover(&self, doc: DocId, cx: &App) -> Task<Option<Vec<u8>>> {
        match &self.service {
            Some(service) => service.cover(doc, cx),
            None => Task::ready(None),
        }
    }

    pub fn set_rate(&mut self, rate: f64, cx: &mut Context<Self>) {
        self.tell_all(&Command::Rate(rate));
        self.change(cx, |service| service.set_rate(rate));
    }

    pub fn set_paint(&mut self, paint: Paint, cx: &mut Context<Self>) {
        self.change(cx, |service| service.set_paint(paint));
    }

    pub fn set_reader(&mut self, id: &str, cx: &mut Context<Self>) {
        self.change(cx, |service| service.set_reader(id));
        let info = &self.info;
        let cast = cast(&info.reader, &info.english_reader);
        self.tell_all(&Command::Voice(cast));
    }

    /// Đọc thử, hoặc thôi đọc thử.
    pub fn sample(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        if id.is_some() {
            self.send(Command::Pause);
        }
        self.change(cx, |service| service.sample(id));
    }

    fn change(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&dyn ListenService)) {
        if let Some(service) = &self.service {
            act(&**service);
            self.refresh(cx);
        }
    }

    // Gói tải về

    pub fn download(&mut self, kit: Kit, cx: &mut Context<Self>) {
        self.change(cx, |service| service.download(kit));
    }

    pub fn pause_download(&mut self, cx: &mut Context<Self>) {
        self.change(cx, |service| service.pause_download());
    }

    pub fn drop_download(&mut self, kit: Kit, cx: &mut Context<Self>) {
        self.change(cx, |service| service.drop_download(kit));
    }

    /// Đang nghe hoặc đang xuất thì dừng hết: tiến trình đọc giọng đang giữ các file này.
    pub fn remove_kit(&mut self, kit: Kit, cx: &mut Context<Self>) {
        self.books.clear();
        self.ration();
        if let Some(service) = &self.service {
            let done = service.remove(kit, cx);
            self.settle(done, cx);
        }
    }

    fn settle(&mut self, done: Task<Result<()>>, cx: &mut Context<Self>) {
        self.problem = None;
        cx.spawn(async move |this, cx| {
            let failed = done.await.err().map(|e| format!("{e:#}"));
            this.update(cx, |this, cx| {
                this.problem = failed;
                this.space = None;
                this.refresh(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn problem(&self) -> Option<&String> {
        self.problem.as_ref().or(self.info.problem.as_ref())
    }

    // Tiếng đã tạo

    pub fn space(&self) -> Option<u64> {
        self.space
    }

    /// Đếm lại dung lượng tiếng đã tạo.
    pub fn count_space(&mut self, cx: &mut Context<Self>) {
        let Some(service) = &self.service else {
            return;
        };
        let count = service.space(None, cx);
        self.counting = Some(cx.spawn(async move |this, cx| {
            let bytes = count.await;
            this.update(cx, |this, cx| {
                this.space = Some(bytes);
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn space_of(&self, doc: DocId, cx: &App) -> Task<u64> {
        match &self.service {
            Some(service) => service.space(Some(doc), cx),
            None => Task::ready(0),
        }
    }

    /// Xóa tiếng đã tạo của một cuốn, hoặc của mọi cuốn. File đã xuất không bị đụng tới.
    pub fn clear(&mut self, doc: Option<DocId>, cx: &mut Context<Self>) -> Task<Result<()>> {
        self.books.retain(|b| doc.is_some_and(|d| d != b.doc));
        self.ration();
        self.space = None;
        cx.notify();
        match &self.service {
            Some(service) => service.clear(doc, cx),
            None => Task::ready(Ok(())),
        }
    }

    pub fn clear_all(&mut self, cx: &mut Context<Self>) {
        let done = self.clear(None, cx);
        self.settle(done, cx);
    }

    // Xuất file

    /// Mở sách để hộp xuất có danh sách chương.
    pub fn prepare_export(&mut self, doc: DocId, cx: &mut Context<Self>) {
        if let Some(at) = self.open(doc, cx) {
            self.books[at].dialog = true;
        }
        cx.notify();
    }

    /// Hộp xuất vừa đóng: sách chỉ mở vì nó thì cất đi.
    pub fn end_export_dialog(&mut self, doc: DocId, cx: &mut Context<Self>) {
        for book in self.books.iter_mut().filter(|b| b.doc == doc) {
            book.dialog = false;
        }
        self.books
            .retain(|b| b.doc != doc || !b.hidden || b.exporting());
        cx.notify();
    }

    /// Danh sách chương và tình trạng của sách, kể cả khi trình nghe đang đóng.
    pub fn any_view(&self, doc: DocId) -> Option<Rc<View>> {
        self.book(doc).map(|b| b.view.clone())
    }

    pub fn export(
        &mut self,
        doc: DocId,
        (pages, chapter): (Range<u32>, Option<usize>),
        (title, cover): (String, Option<Vec<u8>>),
        to: Target,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.open(doc, cx) else {
            return;
        };
        let steps = pages.len() as u32;
        let job = Job {
            pages,
            chapter,
            title,
            author: None,
            cover,
            target: to,
        };
        let book = &mut self.books[at];
        book.talk.send(Command::Export(Arc::new(job)));
        // Kể là đang xuất ngay, để hộp xuất đóng lại không cất sách đi
        let mut view = (*book.view).clone();
        view.export = Some(Exporting::Working(Step::Pages(0, steps)));
        book.view = Rc::new(view);
        cx.notify();
    }

    pub fn stop_export(&mut self, doc: DocId, cx: &mut Context<Self>) {
        let Some(at) = self.books.iter().position(|b| b.doc == doc) else {
            return;
        };
        if self.books[at].hidden {
            self.books.remove(at);
        } else {
            self.books[at].talk.send(Command::StopExport);
        }
        self.space = None;
        cx.notify();
    }

    /// Các trang vừa nghe hết, để ghi vào tiến độ đọc.
    pub fn take_heard(&mut self) -> Vec<ReadEvent> {
        std::mem::take(&mut self.heard)
    }

    /// Dừng mọi thứ trước khi app thoát.
    pub fn stop(&mut self) {
        self.books.clear();
    }
}

/// Phần đã xong của một lượt xuất. Tạo tiếng chiếm gần hết thời gian.
pub fn export_part(step: &Step) -> f32 {
    const LOOK: f32 = 0.1;
    match *step {
        Step::Pages(done, all) => LOOK * done as f32 / all.max(1) as f32,
        Step::Sentences(done, all, _) => LOOK + (1.0 - LOOK) * done as f32 / all.max(1) as f32,
        Step::Writing => 1.0,
    }
}

/// Tên file gợi ý: bỏ các ký tự mà Windows hoặc điện thoại không nhận.
pub fn file_name(title: &str) -> PathBuf {
    let clean: String = (title.chars())
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches('.');
    let clean = if clean.is_empty() {
        "Sách nói"
    } else {
        clean
    };
    PathBuf::from(clean)
}
