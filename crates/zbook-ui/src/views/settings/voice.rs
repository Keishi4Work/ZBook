//! Mục "Giọng đọc": tải giọng, chọn người đọc, cách tô chỗ đang đọc và dung lượng tiếng đã tạo.

use super::ai::{Tap, badge, controls, refused};
use super::{SettingsView, hint, part};
use crate::listen::{Kit, Paint, Reader, VoiceInfo, VoiceState, english_readers, readers};
use crate::strings as s;
use crate::theme::tokens::{radius, size, space};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::{Button, IconButton, Tone, icon, progress, segmented, tag};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, accesskit::Role, div, prelude::FluentBuilder, px,
};
use gpui_kit::TestSupportExt;

impl SettingsView {
    pub(super) fn voice(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let listen = self.models.listen.read(cx);
        let info = listen.info();
        let mut parts = vec![hint(s::VOICE_ABOUT, cx).into_any_element()];
        if info.state == VoiceState::NoRuntime {
            parts.push(hint(s::VOICE_NO_RUNTIME, cx).into_any_element());
            return parts;
        }
        let problem = listen.problem().cloned();
        parts.push(
            div()
                .v_stack()
                .gap(px(space::S8))
                .child(self.kits(info, cx))
                .children(problem.map(|why| refused(why.into(), cx)))
                .children(info.runs.clone().map(|runs| hint(runs, cx)))
                .into_any_element(),
        );
        parts.extend(self.running(cx).map(IntoElement::into_any_element));
        if info.state == VoiceState::Ready {
            let hint = match info.english {
                true => s::MAIN_READERS_HINT,
                false => s::READERS_HINT,
            };
            let main = ["readers", "reader", "sample"];
            let main = self.readers(main, readers(), &info.reader, info, cx);
            parts.push(voices(s::READERS, hint, main, cx));
            if info.english {
                let ids = ["english-readers", "english-reader", "english-sample"];
                let rows = self.readers(ids, english_readers(), &info.english_reader, info, cx);
                parts.push(voices(
                    s::ENGLISH_READERS,
                    s::ENGLISH_READERS_HINT,
                    rows,
                    cx,
                ));
            }
            parts.push(self.paint(info, cx).into_any_element());
        }
        // Xóa giọng rồi thì tiếng đã tạo vẫn chiếm chỗ
        if info.state == VoiceState::Ready || listen.space().is_some_and(|bytes| bytes > 0) {
            parts.push(self.made(cx).into_any_element());
        }
        parts
    }

    fn kits(&self, info: &VoiceInfo, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let rows = Kit::ALL.into_iter().enumerate().map(|(i, kit)| {
            let removing = self.removing.as_deref() == Some(kit.id());
            div()
                .when(i > 0, |d| d.border_t_1().border_color(t.border_subtle))
                .child(self.kit(i, kit, info, cx))
                .children(removing.then(|| self.confirm_kit(kit, cx)))
        });
        div()
            .v_stack()
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(t.border_subtle)
            .overflow_hidden()
            .children(rows)
    }

    fn kit(&self, i: usize, kit: Kit, info: &VoiceInfo, cx: &Context<Self>) -> Div {
        let (name, about, sign, here) = match kit {
            Kit::Voice => (
                s::VOICE_KIT,
                s::VOICE_KIT_HINT,
                IconName::Headphones,
                info.state == VoiceState::Ready,
            ),
            Kit::English => (
                s::ENGLISH_KIT,
                s::ENGLISH_KIT_HINT,
                IconName::Languages,
                info.english,
            ),
            Kit::Words => (
                s::WORDS_KIT,
                s::WORDS_KIT_HINT,
                IconName::Highlighter,
                info.words,
            ),
        };
        let download = info.download(kit).filter(|_| !here);
        let listen = self.models.listen.clone();
        let state = match download {
            Some(download) => badge(download, cx),
            None => here.then(|| tag(s::KIT_READY, Tone::Good, Some(IconName::Check), cx)),
        };
        let act = match download {
            Some(download) => controls(i, download, cx, move |tap, cx| {
                listen.update(cx, |l, cx| match tap {
                    Tap::Go => l.download(kit, cx),
                    Tap::Pause => l.pause_download(cx),
                    Tap::Drop => l.drop_download(kit, cx),
                })
            }),
            None if here => div().child(
                IconButton::new(("remove-kit", i), IconName::Trash2, s::REMOVE_KIT).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.removing = Some(kit.id().to_owned());
                        cx.notify();
                    }),
                ),
            ),
            None => {
                let get =
                    Button::new(("get-kit", i), s::get_kit(kit.size())).icon(IconName::Download);
                let get = match kit {
                    Kit::Voice => get.primary(),
                    Kit::English | Kit::Words => get,
                };
                div().child(
                    get.on_click(move |_, _, cx| listen.update(cx, |l, cx| l.download(kit, cx))),
                )
            }
        };
        let started = download.filter(|d| d.got > 0);
        let line = match download {
            Some(download) => s::download(download),
            None => about.to_owned(),
        };
        div()
            .h_row()
            .gap(px(space::S12))
            .p(px(space::S12))
            .child(icon(sign, size::ICON, theme(cx).text_secondary))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .v_stack()
                    .gap(px(space::S4))
                    .child(
                        div()
                            .h_row()
                            .gap(px(space::S8))
                            .child(div().semibold().child(name))
                            .children(state),
                    )
                    .child(hint(line, cx))
                    .children(started.map(|d| progress(d.part(), cx))),
            )
            .child(act.flex_none())
    }

    fn confirm_kit(&self, kit: Kit, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let keep = Button::new("keep-kit", s::KEEP).on_click(cx.listener(|this, _, window, cx| {
            this.removing = None;
            window.focus(&this.focus, cx);
            cx.notify();
        }));
        let remove = Button::new("drop-kit", s::REMOVE_KIT)
            .icon(IconName::Trash2)
            .color(t.danger)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.removing = None;
                window.focus(&this.focus, cx);
                (this.models.listen).update(cx, |l, cx| l.remove_kit(kit, cx));
                cx.notify();
            }));
        div()
            .h_row()
            .gap(px(space::S8))
            .p(px(space::S12))
            // Thẳng hàng với tên gói
            .pl(px(space::S12 + size::ICON + space::S12))
            .bg(t.bg_sunken)
            .child(hint(s::kit_freed(kit.size()), cx).flex_1().min_w_0())
            .child(keep)
            .child(remove)
    }

    /// Các sách đang xuất.
    fn running(&self, cx: &Context<Self>) -> Option<Div> {
        let exports = self.models.listen.read(cx).exports();
        let library = self.models.library.read(cx);
        let rows: Vec<_> = (exports.into_iter())
            .map(|(doc, done)| {
                let title = library.pdf(doc).map(|p| p.title.clone());
                let line = format!("{}%", (done * 100.0) as u32);
                let stop =
                    IconButton::new(("stop-export", doc.0 as usize), IconName::X, s::STOP_EXPORT)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            (this.models.listen).update(cx, |l, cx| l.stop_export(doc, cx));
                        }));
                div()
                    .h_row()
                    .gap(px(space::S12))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .v_stack()
                            .gap(px(space::S4))
                            .child(
                                div()
                                    .h_row()
                                    .gap(px(space::S8))
                                    .child(
                                        (div().flex_1().min_w_0().truncate())
                                            .child(title.unwrap_or(s::EXPORT_BOOK.into())),
                                    )
                                    .child(hint(line, cx).tabular()),
                            )
                            .child(progress(done, cx)),
                    )
                    .child(stop)
            })
            .collect();
        (!rows.is_empty()).then(|| part(s::EXPORTS).children(rows))
    }

    /// Danh sách giọng để chọn. `ids`: tên của cả danh sách, của một dòng, và của nút nghe thử.
    fn readers(
        &self,
        ids: [&'static str; 3],
        list: &'static [Reader],
        chosen: &str,
        info: &VoiceInfo,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = theme(cx);
        let [all, row, sample] = ids;
        let rows = list.iter().enumerate().map(|(i, r)| {
            let (on, hover, ring) = (r.id == chosen, t.bg_hover, t.focus_ring());
            let playing = info.sample.as_deref() == Some(&*r.id);
            let (sign, label) = if playing {
                (IconName::Pause, s::STOP_SAMPLE)
            } else {
                (IconName::Play, s::SAMPLE)
            };
            let sample = IconButton::new((sample, i), sign, label)
                .on(playing)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let id = (!playing).then_some(&*r.id);
                    (this.models.listen).update(cx, |l, cx| l.sample(id, cx));
                    cx.stop_propagation();
                }));
            let about = s::reader(r.female, r.is_english(), &r.region, &r.style);
            div()
                .id((row, i))
                .test_support()
                .role(Role::RadioButton)
                .aria_label(SharedString::from(r.name.as_str()))
                .aria_selected(on)
                .tab_index(0)
                .h_row()
                .flex_none()
                .gap(px(space::S8))
                .h(px(metrics::READER_ROW))
                .px(px(space::S12))
                .map(|d| match on {
                    true => d.bg(t.accent_soft),
                    false => d.hover(move |d| d.bg(hover)),
                })
                .focus_visible(move |d| d.shadow(ring))
                .on_click(cx.listener(move |this, _, _, cx| {
                    (this.models.listen).update(cx, |l, cx| l.set_reader(&r.id, cx));
                }))
                .child(
                    div()
                        .w(px(size::ICON))
                        .children(on.then(|| icon(IconName::Check, size::ICON, t.accent))),
                )
                .child(div().flex_none().medium().child(r.name.as_str()))
                .child(hint(about, cx).flex_1().min_w_0().truncate())
                .child(sample)
        });
        div()
            .id(all)
            .v_stack()
            .h(px(metrics::READERS_H))
            .overflow_y_scroll()
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(t.border_subtle)
            .children(rows)
            .into_any_element()
    }

    fn paint(&self, info: &VoiceInfo, cx: &Context<Self>) -> Div {
        let listen = self.models.listen.clone();
        // Chưa có gói từng từ thì "Câu và từ" chỉ là một lời hứa suông
        let words = [(Paint::Words, s::PAINT_WORDS)];
        let rest = [
            (Paint::Sentence, s::PAINT_SENTENCE),
            (Paint::Off, s::PAINT_OFF),
        ];
        let items: Vec<_> = (words.into_iter().filter(|_| info.words))
            .chain(rest)
            .collect();
        let on = match info.paint {
            Paint::Words if !info.words => Paint::Sentence,
            paint => paint,
        };
        part(s::PAINT).child(div().flex().child(segmented(
            "voice-paint",
            &items,
            on,
            cx,
            move |paint, _, cx| listen.update(cx, |l, cx| l.set_paint(paint, cx)),
        )))
    }

    fn made(&self, cx: &Context<Self>) -> Div {
        let listen = self.models.listen.read(cx);
        let space = listen.space();
        let line = space.map_or_else(|| s::COUNTING.to_owned(), s::space);
        part(s::MADE_AUDIO).child(
            div()
                .h_row()
                .gap(px(space::S16))
                .child(
                    (div().flex_1().min_w_0().v_stack())
                        .child(line)
                        .child(hint(s::MADE_AUDIO_HINT, cx)),
                )
                .child(
                    Button::new("clear-audio", s::CLEAR_AUDIO)
                        .icon(IconName::Eraser)
                        .disabled(
                            space.is_none_or(|bytes| bytes == 0) || !listen.exports().is_empty(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            (this.models.listen).update(cx, |l, cx| l.clear_all(cx));
                        })),
                ),
        )
    }
}

fn voices(
    title: &'static str,
    about: &'static str,
    list: AnyElement,
    cx: &Context<SettingsView>,
) -> AnyElement {
    let titled = part(title).child(hint(about, cx));
    titled.child(list).into_any_element()
}
