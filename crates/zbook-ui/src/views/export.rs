//! Hộp xuất sách nói: một file hay mỗi chương một file, cả sách hay chương đang xem, rồi chọn nơi lưu.

use super::dialogs::{buttons, frame};
use crate::actions::Cancel;
use crate::listen::{Chapter, Phase, Target};
use crate::model::Models;
use crate::model::listen::file_name;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Button, icon, segmented, spinner};
use gpui::{
    App, Context, DismissEvent, Div, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, PathPromptOptions, Render, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, accesskit::Role, div, prelude::FluentBuilder,
    px,
};
use gpui_kit::TestSupportExt;
use std::ops::Range;
use std::path::PathBuf;
use zbook_core::DocId;

pub struct ExportDialog {
    models: Models,
    doc: DocId,
    title: SharedString,
    pages: u32,
    /// Trang đang xem, để biết "chương này" là chương nào.
    at: u32,
    many: bool,
    this_chapter: bool,
    picking: Option<Task<()>>,
    error: Option<SharedString>,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for ExportDialog {}

impl Focusable for ExportDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Chương chứa trang này, và các trang của nó. Gồm cả trang đầu của chương sau, vì chương có thể kết thúc giữa trang.
fn chapter_at(chapters: &[Chapter], page: u32, total: u32) -> Option<(usize, Range<u32>)> {
    let i = chapters.iter().rposition(|c| c.page <= page)?;
    let end = chapters.get(i + 1).map_or(total, |next| next.page + 1);
    Some((i, chapters[i].page..end.min(total)))
}

impl ExportDialog {
    pub fn new(
        models: Models,
        doc: DocId,
        title: SharedString,
        pages: u32,
        at: u32,
        cx: &mut Context<Self>,
    ) -> Self {
        models.listen.update(cx, |l, cx| l.prepare_export(doc, cx));
        cx.observe(&models.listen, |_, _, cx| cx.notify()).detach();
        cx.on_release(move |this, cx| {
            let listen = this.models.listen.clone();
            listen.update(cx, |l, cx| l.end_export_dialog(doc, cx));
        })
        .detach();
        Self {
            models,
            doc,
            title,
            pages,
            at,
            many: false,
            this_chapter: false,
            picking: None,
            error: None,
            focus: cx.focus_handle(),
        }
    }

    /// `None` khi còn đang tìm chương.
    fn chapters(&self, cx: &App) -> Option<Result<Vec<Chapter>, String>> {
        let view = self.models.listen.read(cx).any_view(self.doc)?;
        match &view.phase {
            Phase::Opening(..) => None,
            Phase::Fault(why) if view.chapters.is_empty() => Some(Err(why.clone())),
            _ => Some(Ok(view.chapters.to_vec())),
        }
    }

    /// Phần sẽ xuất: các trang, chương nếu chỉ xuất một chương, và tên.
    fn part(&self, chapters: &[Chapter]) -> (Range<u32>, Option<usize>, String) {
        let one = chapter_at(chapters, self.at, self.pages).filter(|_| self.this_chapter);
        match one {
            Some((i, pages)) => {
                let title = format!("{}, {}", self.title, chapters[i].title);
                (pages, Some(i), title)
            }
            None => (0..self.pages, None, self.title.to_string()),
        }
    }

    fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(chapters)) = self.chapters(cx) else {
            return;
        };
        let (pages, chapter, title) = self.part(&chapters);
        let many = self.many && chapter.is_none();
        self.error = None;
        let name = file_name(&title);
        let home = std::env::home_dir().unwrap_or_default();
        let file = (!many).then(|| {
            let name = format!("{}.m4b", name.display());
            cx.prompt_for_new_path(&home, Some(&name))
        });
        let folder = many.then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(s::EXPORT_WHERE.into()),
            })
        });
        let cover = self.models.listen.read(cx).cover(self.doc, cx);
        self.picking = Some(cx.spawn_in(window, async move |this, cx| {
            let picked: anyhow::Result<Option<PathBuf>> = async {
                Ok(match (file, folder) {
                    (Some(file), _) => file.await??,
                    (_, Some(folder)) => folder.await??.and_then(|mut paths| paths.pop()),
                    _ => None,
                })
            }
            .await;
            let cover = cover.await;
            this.update(cx, |this, cx| {
                this.picking = None;
                cx.notify();
                let path = match picked {
                    Ok(Some(path)) => path,
                    Ok(None) => return,
                    Err(e) => {
                        this.error = Some(s::failed(&format!("{e:#}")).into());
                        return;
                    }
                };
                let to = if many {
                    // Mỗi sách một thư mục, để vài chục file không trộn vào thư mục đang có
                    Target::Tracks(path.join(name))
                } else {
                    Target::Book(book_path(path))
                };
                let (doc, part) = (this.doc, (pages, chapter));
                (this.models.listen)
                    .update(cx, |l, cx| l.export(doc, part, (title, cover), to, cx));
                cx.emit(DismissEvent);
            })
            .ok();
        }));
        cx.notify();
    }

    fn choice(
        &self,
        id: &'static str,
        many: bool,
        (label, about): (&'static str, &'static str),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let t = theme(cx);
        let (on, ring) = (self.many == many, t.focus_ring());
        let dot = if on { t.accent } else { t.text_tertiary };
        div()
            .id(id)
            .test_support()
            .role(Role::RadioButton)
            .aria_label(label)
            .aria_selected(on)
            .tab_index(0)
            .flex()
            .gap(px(space::S12))
            .p(px(space::S12))
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(if on { t.accent } else { t.border_subtle })
            .when(on, |d| d.bg(t.accent_soft))
            .focus_visible(move |d| d.shadow(ring))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.many = many;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .mt(px(space::S2))
                    .size(px(size::ICON))
                    .rounded_full()
                    .border_1()
                    .border_color(dot)
                    .children(on.then(|| {
                        div()
                            .size(px(metrics::RADIO_DOT))
                            .rounded_full()
                            .bg(t.accent)
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_stack()
                    .gap(px(space::S2))
                    .child(div().medium().child(label))
                    .child(super::settings::hint(about, cx)),
            )
    }

    fn body(&self, chapters: &[Chapter], cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let one = chapter_at(chapters, self.at, self.pages).filter(|_| chapters.len() > 1);
        let view = cx.weak_entity();
        let part = one.map(|(i, _)| {
            let items = [(false, s::EXPORT_WHOLE), (true, s::EXPORT_CHAPTER)];
            let pick = segmented("export-part", &items, self.this_chapter, cx, {
                move |this_chapter, _, cx| {
                    view.update(cx, |this, cx| {
                        this.this_chapter = this_chapter;
                        cx.notify();
                    })
                    .ok();
                }
            });
            let name = chapters[i].title.clone();
            div()
                .v_stack()
                .gap(px(space::S6))
                .child(div().text(text::LABEL).medium().child(s::EXPORT_PART))
                .child(div().flex().child(pick))
                .children((self.this_chapter).then(|| div().truncate().child(name)))
        });
        let (pages, chapter, _) = self.part(chapters);
        let count = if chapter.is_some() { 1 } else { chapters.len() };
        let listen = self.models.listen.read(cx);
        let speed = listen.any_view(self.doc).and_then(|v| v.speed);
        div()
            .v_stack()
            .gap(px(space::S12))
            .children(part)
            .children(chapter.is_none().then(|| {
                div()
                    .v_stack()
                    .gap(px(space::S8))
                    .child(self.choice(
                        "export-one",
                        false,
                        (s::EXPORT_ONE, s::EXPORT_ONE_HINT),
                        cx,
                    ))
                    .child(self.choice(
                        "export-many",
                        true,
                        (s::EXPORT_MANY, s::EXPORT_MANY_HINT),
                        cx,
                    ))
            }))
            .child(div().text_color(t.text_secondary).child(s::export_guess(
                pages.len() as u32,
                count,
                speed,
            )))
            .child(
                div()
                    .flex()
                    .gap(px(space::S8))
                    .text(text::LABEL)
                    .text_color(t.text_secondary)
                    .child(icon(IconName::Info, size::ICON, t.text_tertiary))
                    .child(div().flex_1().min_w_0().child(s::EXPORT_STAY)),
            )
    }
}

impl Render for ExportDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx);
        let chapters = self.chapters(cx);
        let ready = matches!(chapters, Some(Ok(_)));
        let mut error = self.error.clone();
        let body = match chapters {
            Some(Ok(chapters)) => self.body(&chapters, cx),
            Some(Err(why)) => {
                error = error.or(Some(s::export_failed(&why).into()));
                div()
            }
            None => div()
                .h_row()
                .gap(px(space::S8))
                .text_color(t.text_secondary)
                .child(spinner("export-looking", size::ICON, t.text_secondary, cx))
                .child(s::EXPORT_LOOKING),
        };
        frame(
            s::export_title(&self.title).into(),
            metrics::DIALOG_WIDE_W,
            cx,
        )
        .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(DismissEvent)))
        .child(body)
        .children(error.map(|why| div().text_color(t.danger).child(why)))
        .child(
            buttons()
                .child(
                    Button::new("cancel", s::CANCEL)
                        .track_focus(&self.focus)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                )
                .child(
                    Button::new("export", s::EXPORT_WHERE)
                        .primary()
                        .icon(IconName::Download)
                        .disabled(!ready || self.picking.is_some())
                        .on_click(cx.listener(|this, _, window, cx| this.go(window, cx))),
                ),
        )
    }
}

/// Người dùng xóa mất đuôi file thì thêm lại. Hộp lưu chưa hỏi về tên mới này, nên không ghi đè file đang có.
fn book_path(path: PathBuf) -> PathBuf {
    let known = |e: &std::ffi::OsStr| {
        let e = e.to_ascii_lowercase();
        ["m4b", "m4a", "mp4"].iter().any(|k| e == *k)
    };
    if path.extension().is_some_and(known) {
        return path;
    }
    let with = |tail: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(tail);
        PathBuf::from(name)
    };
    let mut free = with(".m4b");
    let mut n = 2;
    while free.exists() {
        free = with(&format!(" ({n}).m4b"));
        n += 1;
    }
    free
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chapter_runs_through_the_first_page_of_the_next_one() {
        let chapter = |page| Chapter {
            title: format!("Chương {page}"),
            page,
        };
        let all = [chapter(3), chapter(10)];
        assert_eq!(chapter_at(&all, 2, 20), None);
        assert_eq!(chapter_at(&all, 9, 20), Some((0, 3..11)));
        assert_eq!(chapter_at(&all, 10, 20), Some((1, 10..20)));
    }

    #[test]
    fn a_name_without_its_ending_gets_one_and_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name);
        assert_eq!(book_path(at("a.M4B")), at("a.M4B"));
        assert_eq!(book_path(at("Tập 1.5")), at("Tập 1.5.m4b"));
        std::fs::write(at("b.m4b"), "").unwrap();
        assert_eq!(book_path(at("b.m4b")), at("b.m4b"));
        assert_eq!(book_path(at("b")), at("b (2).m4b"));
    }
}
