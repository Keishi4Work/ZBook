//! Việc nền: dòng ở chân sidebar, dòng ở thanh dưới của pane PDF, và bảng mở ra từ hai chỗ đó.

use crate::actions::*;
use crate::ai::{Download, Loading};
use crate::model::Models;
use crate::model::library::Library;
use crate::service::{DocJob, DocStatus, FailedPage, ItemId, JobState, Jobs, PdfItem};
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::float;
use crate::ui::{Button, IconButton, icon, progress, spinner};
use crate::views::settings::Section;
use gpui::{
    Action, AnyElement, App, ClickEvent, Context, DismissEvent, Div, EventEmitter, FocusHandle,
    Focusable, Hsla, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;
use zbook_ai::model::find;
use zbook_core::{DocId, PageIx};

/// Bản tóm tắt ở chân sidebar.
#[derive(Debug, PartialEq)]
pub struct Foot {
    pub label: SharedString,
    /// Lý do, cách sửa hoặc phần còn lại, hiện khi rê chuột.
    pub detail: Option<SharedString>,
    pub part: Option<f32>,
    /// Cần người dùng làm gì đó.
    pub alert: bool,
}

/// Nhiều việc cùng lúc thì nói việc có mức cao nhất (`ui/system.md` mục 3). Không có việc gì thì không nói gì.
pub fn foot(library: &Library, download: Option<&Download>) -> Option<Foot> {
    let jobs = &library.jobs;
    let line = |label: &'static str, part| Foot {
        label: label.into(),
        detail: None,
        part,
        alert: false,
    };
    let trouble = |label: &'static str, why: SharedString| Foot {
        label: label.into(),
        detail: Some(why),
        part: None,
        alert: true,
    };
    match &jobs.state {
        JobState::DiskFull => return Some(trouble(s::JOB_DISK_FULL, s::DISK_FULL_HOW.into())),
        JobState::Blocked(why) => return Some(trouble(s::JOB_BLOCKED, why.clone())),
        JobState::OcrBlocked(why) => return Some(trouble(s::JOB_OCR_BLOCKED, why.clone())),
        _ => {}
    }
    if let Some(failed) = library.new_failures() {
        return Some(Foot {
            label: s::pages_failed(failed).into(),
            detail: None,
            part: None,
            alert: true,
        });
    }
    Some(match &jobs.state {
        JobState::Ocr | JobState::WaitingForAi if jobs.paused => line(s::JOB_PAUSED, jobs.part),
        JobState::WaitingForAi => line(s::JOB_WAITING_AI, jobs.part),
        JobState::Ocr => line(s::JOB_OCR, jobs.part),
        JobState::Checking => line(s::JOB_CHECKING, jobs.part),
        _ => {
            let download = download.filter(|d| d.is_running())?;
            Foot {
                label: s::loading_model(download).into(),
                detail: Some(s::download(download).into()),
                part: Some(download.part()),
                alert: false,
            }
        }
    })
}

/// Trạng thái nhận dạng chữ của một PDF, ở thanh dưới pane của nó.
#[derive(Debug, PartialEq)]
pub enum Strip {
    /// Phần đã nhận dạng, 0 đến 1.
    Ring(f32, String),
    Sign(IconName, String),
    Failed(String),
    Plain(&'static str),
}

pub fn strip(pdf: &PdfItem, jobs: &Jobs) -> Option<Strip> {
    let job = jobs.docs.iter().find(|d| d.id == pdf.id);
    let at = match pdf.status {
        DocStatus::Checking => return Some(Strip::Plain(s::CHECKING)),
        DocStatus::Ready => {
            let failed = job.map(|j| j.failed).filter(|n| *n > 0)?;
            return Some(Strip::Failed(s::pages_failed(failed)));
        }
        DocStatus::Ocr { done, total } => (done, total),
        DocStatus::Queued => job?.ocr,
        _ => return None,
    };
    let label = match jobs.state {
        _ if jobs.paused => return Some(Strip::Sign(IconName::Pause, s::ocr_paused(at))),
        JobState::WaitingForAi => s::ocr_rests(at),
        _ if job.is_some_and(|j| !j.busy) => s::job_queued(at),
        _ => s::ocr(at.0, at.1),
    };
    Some(Strip::Ring(at.0 as f32 / at.1.max(1) as f32, label))
}

/// Danh sách trang lỗi của một file, thay cho danh sách việc.
struct Failed {
    doc: DocId,
    /// Số trang lỗi lúc nạp: đổi thì nạp lại.
    count: u32,
    /// `None`: đang nạp.
    pages: Option<Result<Vec<FailedPage>, SharedString>>,
}

pub struct JobsView {
    models: Models,
    failed: Option<Failed>,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for JobsView {}

impl Focusable for JobsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Màu của một dòng.
#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Plain,
    Warn,
    Bad,
}

struct Row {
    icon: IconName,
    title: SharedString,
    sub: SharedString,
    part: Option<f32>,
    tone: Tone,
    acts: Vec<AnyElement>,
}

impl JobsView {
    pub fn new(models: Models, failed: Option<DocId>, cx: &mut Context<Self>) -> Self {
        cx.observe(&models.library, |this, _, cx| this.jobs_changed(cx))
            .detach();
        cx.observe(&models.ai, |_, _, cx| cx.notify()).detach();
        let mut view = Self {
            models,
            failed: None,
            focus: cx.focus_handle(),
        };
        view.see(cx);
        if let Some(doc) = failed {
            view.show_failed(doc, cx);
        }
        view
    }

    /// Bảng đang mở thì trang lỗi nào cũng đã được thấy.
    fn see(&self, cx: &mut Context<Self>) {
        // Chỉ báo khi có gì mới, không thì hai bên gọi nhau mãi
        self.models.library.update(cx, |library, cx| {
            if library.see_failures() {
                cx.notify();
            }
        });
    }

    fn jobs_changed(&mut self, cx: &mut Context<Self>) {
        self.see(cx);
        if let Some(open) = &self.failed {
            let doc = open.doc;
            let now = self
                .models
                .library
                .read(cx)
                .job(doc)
                .map_or(0, |j| j.failed);
            if now == 0 {
                self.failed = None;
            } else if now != open.count {
                self.show_failed(doc, cx);
            }
        }
        cx.notify();
    }

    fn show_failed(&mut self, doc: DocId, cx: &mut Context<Self>) {
        let count = self
            .models
            .library
            .read(cx)
            .job(doc)
            .map_or(0, |j| j.failed);
        // Nạp lại thì giữ danh sách cũ tới khi có danh sách mới
        let pages = self.failed.take().filter(|f| f.doc == doc);
        self.failed = Some(Failed {
            doc,
            count,
            pages: pages.and_then(|f| f.pages),
        });
        let load = self.models.service.failed_pages(doc, cx);
        cx.spawn(async move |this, cx| {
            let pages = load.await.map_err(|e| s::sentence(&e.to_string()).into());
            this.update(cx, |this, cx| {
                if let Some(open) = this.failed.as_mut().filter(|f| f.doc == doc) {
                    open.pages = Some(pages);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.failed = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Esc: từ danh sách trang lỗi về danh sách việc, rồi mới đóng bảng.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.failed {
            Some(_) => self.back(window, cx),
            None => cx.emit(DismissEvent),
        }
    }

    fn send(&self, action: impl Action, window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
        self.models.dispatch(action, window, cx);
    }

    fn open(&self, doc: DocId, page: PageIx, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.models.library.read(cx);
        if library.has(ItemId::Pdf(doc)) {
            let action = OpenPage {
                item: ItemId::Pdf(doc),
                page: Some(page),
                place: Place::Focused,
            };
            return self.send(action, window, cx);
        }
        let Some(project) = library.job(doc).map(|j| j.project) else {
            return;
        };
        (self.models.library).update(cx, |library, _| {
            library.landing = Some((project, doc, page))
        });
        self.send(OpenProject(project), window, cx);
    }

    /// Tên trong project đang mở có thể vừa được đổi.
    fn title(&self, job: &DocJob, cx: &App) -> SharedString {
        let library = self.models.library.read(cx);
        library
            .title(ItemId::Pdf(job.id))
            .unwrap_or(job.title.clone())
    }

    fn act<A: Action + Clone>(
        &self,
        action: A,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<A> {
        let models = self.models.clone();
        move |_, window, cx| models.dispatch(action.clone(), window, cx)
    }

    /// Việc đang bị chặn vì chuyện của cả máy.
    fn trouble(&self, state: &JobState, cx: &Context<Self>) -> Option<Row> {
        let (sign, title, sub) = match state {
            JobState::DiskFull => (
                IconName::HardDrive,
                s::JOB_DISK_FULL,
                s::DISK_FULL_HOW.into(),
            ),
            JobState::Blocked(why) => (
                IconName::TriangleAlert,
                s::JOB_BLOCKED,
                s::sentence(why).into(),
            ),
            JobState::OcrBlocked(why) => (IconName::TriangleAlert, s::JOB_OCR_BLOCKED, why.clone()),
            _ => return None,
        };
        let retry = small("retry-jobs", s::RETRY).on_click(self.act(RetryJobs));
        let how = matches!(state, JobState::OcrBlocked(_)).then(|| {
            small("fix-ocr", s::OCR_HOW).on_click(cx.listener(|this, _, window, cx| {
                cx.emit(DismissEvent);
                this.models.open_settings(Section::Ocr, window, cx);
            }))
        });
        Some(Row {
            icon: sign,
            title: title.into(),
            sub,
            part: None,
            tone: Tone::Bad,
            acts: (how.into_iter().chain([retry]))
                .map(IntoElement::into_any_element)
                .collect(),
        })
    }

    fn failed_row(&self, job: &DocJob, cx: &Context<Self>) -> Row {
        let doc = job.id;
        let see = small(("see-failed", doc.0 as usize), s::VIEW)
            .on_click(cx.listener(move |this, _, _, cx| this.show_failed(doc, cx)));
        let retry =
            small(("retry-failed", doc.0 as usize), s::RETRY).on_click(self.act(RetryPages(doc)));
        Row {
            icon: IconName::TriangleAlert,
            title: self.title(job, cx),
            sub: s::pages_failed(job.failed).into(),
            part: None,
            tone: Tone::Warn,
            acts: vec![see.into_any_element(), retry.into_any_element()],
        }
    }

    fn work_row(&self, job: &DocJob, jobs: &Jobs, cx: &Context<Self>) -> Row {
        let ocr = job.ocr.0 < job.ocr.1;
        let stopped = matches!(
            jobs.state,
            JobState::DiskFull | JobState::Blocked(_) | JobState::OcrBlocked(_)
        );
        // Lấy chữ thì không tạm dừng được, và luôn xong trước khi nhận dạng
        let reading = job.pages == 0 || job.pending > 0;
        let (sign, sub) = if reading {
            match (job.busy, job.pages) {
                (true, 0) => (IconName::FileText, s::JOB_OPENING.to_owned()),
                (true, n) => (IconName::FileText, s::reading_text(n - job.pending, n)),
                (false, 0) => (IconName::Clock, s::JOB_QUEUED.to_owned()),
                (false, _) => (IconName::Clock, s::job_queued((0, job.pending))),
            }
        } else if jobs.paused {
            (IconName::Pause, s::ocr_paused_at(job.ocr))
        } else if jobs.state == JobState::WaitingForAi && job.ocr.0 > 0 {
            (IconName::ScanText, s::ocr_resting(job.ocr))
        } else if job.busy && !stopped {
            (IconName::ScanText, s::ocr_left(job.ocr, job.minutes))
        } else {
            (IconName::Clock, s::job_queued(job.ocr))
        };
        let part = if reading {
            (job.busy && job.pages > 0)
                .then(|| (job.pages - job.pending) as f32 / job.pages.max(1) as f32)
        } else {
            (job.ocr.0 > 0 || job.busy).then(|| job.ocr.0 as f32 / job.ocr.1.max(1) as f32)
        };
        // Cả hàng đợi dừng và chạy cùng nhau, nên nút chỉ ở file đang làm dở
        let button = (ocr && !reading && !stopped && part.is_some()).then(|| {
            let (name, label) = match jobs.paused {
                true => (IconName::Play, s::RESUME_OCR),
                false => (IconName::Pause, s::PAUSE_OCR),
            };
            IconButton::new(("pause-ocr", job.id.0 as usize), name, label)
                .small()
                .on_click(self.act(PauseOcr(!jobs.paused)))
                .into_any_element()
        });
        Row {
            icon: sign,
            title: self.title(job, cx),
            sub: sub.into(),
            part,
            tone: Tone::Plain,
            acts: button.into_iter().collect(),
        }
    }

    fn download_row(&self, download: &Download, cx: &Context<Self>) -> Row {
        let id = download.id.clone();
        let name = find(&id).map(|m| m.name.clone());
        let ai = self.models.ai.clone();
        let (go, drop) = ((ai.clone(), id.clone()), (ai.clone(), id));
        let resume = IconButton::new("go-download", IconName::Play, s::RESUME_DOWNLOAD)
            .small()
            .on_click(move |_, _, cx| go.0.update(cx, |ai, cx| ai.download(&go.1, cx)));
        let pause = IconButton::new("go-download", IconName::Pause, s::PAUSE_DOWNLOAD)
            .small()
            .on_click(move |_, _, cx| ai.update(cx, |ai, cx| ai.pause_download(cx)));
        // Bỏ là mất phần đã tải: chỉ hiện khi đã dừng, như trong Cài đặt
        let give_up = IconButton::new("drop-download", IconName::X, s::DROP_DOWNLOAD)
            .small()
            .on_click(move |_, _, cx| drop.0.update(cx, |ai, cx| ai.drop_download(&drop.1, cx)));
        let settings = || {
            small("download-settings", s::VIEW).on_click(cx.listener(|this, _, window, cx| {
                cx.emit(DismissEvent);
                this.models.open_settings(Section::Ai, window, cx);
            }))
        };
        let (sign, tone, acts) = match &download.state {
            Loading::Running { .. } => (
                IconName::Download,
                Tone::Plain,
                vec![pause.into_any_element()],
            ),
            Loading::Offline => (
                IconName::WifiOff,
                Tone::Warn,
                vec![pause.into_any_element()],
            ),
            Loading::Checking => (IconName::Download, Tone::Plain, vec![]),
            Loading::Paused => (
                IconName::Pause,
                Tone::Plain,
                vec![give_up.into_any_element(), resume.into_any_element()],
            ),
            _ => (
                IconName::TriangleAlert,
                Tone::Warn,
                vec![settings().into_any_element()],
            ),
        };
        Row {
            icon: sign,
            title: name.unwrap_or_default().into(),
            sub: s::download(download).into(),
            part: (download.got > 0).then(|| download.part()),
            tone,
            acts,
        }
    }

    fn rows(&self, cx: &Context<Self>) -> Vec<Row> {
        let jobs = &self.models.library.read(cx).jobs;
        let mut work: Vec<_> = jobs.docs.iter().filter(|d| d.is_waiting()).collect();
        work.sort_by_key(|d| !d.busy);
        let failed = jobs.docs.iter().filter(|d| d.failed > 0);
        let mut rows: Vec<Row> = self.trouble(&jobs.state, cx).into_iter().collect();
        rows.extend(failed.map(|d| self.failed_row(d, cx)));
        rows.extend(work.into_iter().map(|d| self.work_row(d, jobs, cx)));
        let ai = self.models.ai.read(cx);
        rows.extend(ai.info().download().map(|d| self.download_row(d, cx)));
        rows
    }

    /// "Dừng tất cả" hoặc "Tiếp tục tất cả": nhận dạng chữ và tải model.
    fn all(&self, cx: &Context<Self>) -> Option<Button> {
        let jobs = &self.models.library.read(cx).jobs;
        let ocr = matches!(jobs.state, JobState::Ocr | JobState::WaitingForAi);
        let download = self.models.ai.read(cx).info().download();
        let loading =
            download.is_some_and(|d| matches!(d.state, Loading::Running { .. } | Loading::Offline));
        let held = download.filter(|d| d.state == Loading::Paused);
        let stop = (ocr && !jobs.paused) || loading;
        if !stop && !(ocr && jobs.paused) && held.is_none() {
            return None;
        }
        let held = held.map(|d| d.id.clone());
        let label = if stop {
            s::JOBS_PAUSE_ALL
        } else {
            s::JOBS_RESUME_ALL
        };
        Some(
            small("all-jobs", label).on_click(cx.listener(move |this, _, window, cx| {
                if ocr {
                    this.models.dispatch(PauseOcr(stop), window, cx);
                }
                this.models.ai.update(cx, |ai, cx| match &held {
                    _ if loading => ai.pause_download(cx),
                    Some(id) if !stop => ai.download(id, cx),
                    _ => {}
                });
            })),
        )
    }

    fn list(&self, cx: &Context<Self>) -> (Option<Button>, Vec<AnyElement>, Option<SharedString>) {
        let jobs = &self.models.library.read(cx).jobs;
        let rows = self.rows(cx);
        if rows.is_empty() {
            return (None, vec![self.idle(jobs, cx).into_any_element()], None);
        }
        let ocr = (jobs.docs.iter()).any(|d| d.pending == 0 && d.ocr.0 < d.ocr.1);
        let work = jobs.docs.iter().any(DocJob::is_waiting);
        let note = match &jobs.state {
            _ if ocr && jobs.paused => Some(s::JOBS_STILL_READABLE.into()),
            JobState::Ocr if ocr => Some(s::JOBS_VIEWED_FIRST.into()),
            JobState::Idle if !work => match &jobs.docs[..] {
                [one] => Some(s::rest_found(one.pages.saturating_sub(one.failed)).into()),
                _ => None,
            },
            _ => None,
        };
        let rows = rows.into_iter().enumerate();
        let rows = rows
            .map(|(i, r)| row(i, r, cx).into_any_element())
            .collect();
        (self.all(cx), rows, note)
    }

    fn idle(&self, jobs: &Jobs, cx: &App) -> Div {
        let t = theme(cx);
        let found = (self.models.library.read(cx).current.as_ref()).is_some_and(|p| {
            !p.pdfs.is_empty() && p.pdfs.iter().all(|p| p.status == DocStatus::Ready)
        });
        let done = jobs.last_done.as_ref();
        div()
            .v_stack()
            .items_center()
            .text_center()
            .gap(px(space::S4))
            .px(px(space::S16))
            .py(px(space::S24))
            .child(icon(IconName::Check, size::ICON, t.success))
            .child(if found {
                s::JOBS_ALL_FOUND
            } else {
                s::JOBS_NONE
            })
            .children(done.map(|(title, pages)| {
                div()
                    .text(text::LABEL)
                    .text_color(t.text_secondary)
                    .child(s::just_recognized(title, *pages))
            }))
    }

    fn failed_pages(&self, open: &Failed, cx: &Context<Self>) -> Vec<AnyElement> {
        let t = theme(cx);
        let say = |line: AnyElement| {
            let line = div().px(px(space::S12)).py(px(space::S8)).child(line);
            vec![line.into_any_element()]
        };
        let pages = match &open.pages {
            None => return say(spinner("loading-failed", size::ICON, t.text_secondary, cx)),
            Some(Err(why)) => return say(why.clone().into_any_element()),
            Some(Ok(pages)) => pages,
        };
        let (doc, hover, ring) = (open.doc, t.bg_hover, t.focus_ring());
        let row = |failed: &FailedPage| {
            let page = failed.page;
            let title = s::page_n(page.display());
            let why = failed.why.clone();
            div()
                .id(("failed-page", page.0 as usize))
                .test_support()
                .role(Role::Button)
                .aria_label(format!("{title}, {why}"))
                .tab_index(0)
                .h_row()
                .flex_none()
                .h(px(metrics::QUICK_ROW))
                .px(px(space::S12))
                .gap(px(space::S8))
                .hover(move |d| d.bg(hover))
                .focus_visible({
                    let ring = ring.clone();
                    move |d| d.shadow(ring)
                })
                .on_click(cx.listener(move |this, _, window, cx| this.open(doc, page, window, cx)))
                .child(
                    div()
                        .w(px(metrics::JOBS_PAGE_W))
                        .flex_none()
                        .tabular()
                        .child(title),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text(text::LABEL)
                        .text_color(t.text_secondary)
                        .child(why),
                )
                .child(icon(
                    IconName::ArrowUpRight,
                    metrics::ICON_SM,
                    t.text_tertiary,
                ))
                .into_any_element()
        };
        pages.iter().map(row).collect()
    }
}

/// Nút chữ trong một hàng của bảng.
fn small(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id, label).ghost().height(size::HIT_MIN)
}

fn row(i: usize, row: Row, cx: &App) -> impl IntoElement + use<> {
    let t = theme(cx);
    let (mark, sub): (Hsla, Hsla) = match row.tone {
        Tone::Plain => (t.text_secondary, t.text_secondary),
        Tone::Warn => (t.warning, t.warning),
        Tone::Bad => (t.danger, t.danger),
    };
    div()
        .flex()
        .flex_none()
        .items_start()
        .gap(px(space::S8))
        .py(px(space::S8))
        .pl(px(space::S12))
        .pr(px(space::S8))
        .when(i > 0, |d| d.border_t_1().border_color(t.border_subtle))
        .id(("job", i))
        .test_support()
        .role(Role::ListItem)
        .aria_label(format!("{}, {}", row.title, row.sub))
        .child(
            div()
                .flex_none()
                .pt(px(space::S2))
                .child(icon(row.icon, size::ICON, mark)),
        )
        .child(
            div()
                .v_stack()
                .flex_1()
                .min_w_0()
                .gap(px(space::S2))
                .child(div().truncate().medium().child(row.title))
                .child(
                    div()
                        .text(text::LABEL)
                        .tabular()
                        .text_color(sub)
                        .child(row.sub),
                )
                .children((row.part).map(|part| div().pt(px(space::S4)).child(progress(part, cx)))),
        )
        .child(
            div()
                .h_row()
                .flex_none()
                .gap(px(space::S2))
                .children(row.acts),
        )
}

impl Render for JobsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let (back, title, act, body, note) = match &self.failed {
            Some(open) => {
                let job = self.models.library.read(cx).job(open.doc);
                let title = job.map(|j| self.title(j, cx)).unwrap_or_default();
                let retry = small("retry-all", s::retry_failed(open.count))
                    .icon(IconName::RotateCw)
                    .on_click(self.act(RetryPages(open.doc)));
                let back = IconButton::new("jobs-back", IconName::ArrowLeft, s::JOBS_BACK)
                    .small()
                    .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)));
                let act = (open.count > 0).then_some(retry);
                (Some(back), title, act, self.failed_pages(open, cx), None)
            }
            None => {
                let (act, rows, note) = self.list(cx);
                (None, s::JOBS.into(), act, rows, note)
            }
        };
        float(cx)
            .track_focus(&self.focus)
            .key_context(LIST)
            .id("jobs-panel")
            .test_support()
            .role(Role::Dialog)
            .aria_label(s::JOBS)
            .occlude()
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.cancel(window, cx)))
            .v_stack()
            .w(px(metrics::JOBS_W))
            .overflow_hidden()
            .rounded(px(radius::CARD))
            .text(text::UI)
            .child(
                div()
                    .h_row()
                    .flex_none()
                    .gap(px(space::S8))
                    .h(px(metrics::CARD_HEAD))
                    .pl(px(if back.is_some() {
                        space::S4
                    } else {
                        space::S12
                    }))
                    .pr(px(space::S6))
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .children(back)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text(text::LABEL)
                            .medium()
                            .child(title),
                    )
                    .children(act),
            )
            .child(
                div()
                    .id("jobs-list")
                    .v_stack()
                    .max_h(px(metrics::JOBS_MAX_H))
                    .overflow_y_scroll()
                    .children(body),
            )
            .children(note.map(|note| {
                div()
                    .flex_none()
                    .px(px(space::S12))
                    .py(px(space::S8))
                    .border_t_1()
                    .border_color(t.border_subtle)
                    .text(text::LABEL)
                    .text_color(t.text_secondary)
                    .child(note)
            }))
    }
}
