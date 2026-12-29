//! Nghe sách trong [`PdfView`]: tô chỗ đang đọc, cuộn theo, làm mờ phần không đọc, và dải điều khiển.

use super::select::line_rects;
use super::{Jump, PdfView, Selection, ViewAnchor, paper_bg};
use crate::actions::{ExportBook, ListenPaint, ListenRate, OpenVoiceSettings, StopExport};
use crate::listen::{Paint, Phase, RATES, Sentence, Span, View};
use crate::model::Listen;
use crate::service::PaperTheme;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::{MenuEntry, MenuItem};
use crate::ui::{Button, IconButton, Tip, icon, spinner};
use crate::views::settings::Section;
use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, Hsla, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, StatefulInteractiveElement, Styled, Window, accesskit::Role, div,
    prelude::FluentBuilder, px, relative,
};
use gpui_kit::TestSupportExt;
use std::ops::Range;
use zbook_core::PageIx;
use zbook_core::anchor::TextPos;

/// Phần của việc nghe mà mỗi tab giữ riêng.
#[derive(Default)]
pub(super) struct Voice {
    /// Người dùng đã tự cuộn đi chỗ khác nên trang thôi chạy theo.
    free: bool,
    /// Từ gần nhất đã xem có cần cuộn không: trang, ký tự.
    followed: Option<(u32, u32)>,
    /// Chỗ đang đọc nằm ngoài vùng nhìn.
    away: bool,
    /// Thẻ AI đang mở ở khung hình trước.
    carded: bool,
}

/// Các chữ liền nhau trên một trang gộp lại, để tô một mạch qua dấu cách.
fn runs<'a>(spans: impl Iterator<Item = &'a Span>) -> Vec<(u32, Range<u32>)> {
    let mut out: Vec<(u32, Range<u32>)> = Vec::new();
    for span in spans {
        match out.last_mut() {
            Some((page, run))
                if *page == span.page && (run.end..=run.end + 2).contains(&span.chars.start) =>
            {
                run.end = span.chars.end;
            }
            _ => out.push((span.page, span.chars.clone())),
        }
    }
    out
}

fn spans(sentence: &Sentence) -> impl Iterator<Item = &Span> {
    sentence.words.iter().flat_map(|w| &w.spans)
}

fn selection((page, run): (u32, Range<u32>)) -> Selection {
    let at = |ch| TextPos {
        page: PageIx(page),
        ch,
    };
    Selection {
        anchor: at(run.start),
        head: at(run.end),
    }
}

/// Chỗ mắt cần nhìn: từ đang đọc, không biết từ thì đầu câu.
fn spot(view: &View) -> Option<&Span> {
    let word = view.word_spans().next();
    word.or_else(|| view.sentence.as_deref().and_then(|s| spans(s).next()))
}

impl PdfView {
    /// Nút "Nghe" và `Ctrl+Shift+L`: bắt đầu từ đoạn đang chọn hoặc dòng đầu tiên đang thấy. Đang nghe thì tạm dừng.
    pub fn listen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let listen = self.models.listen.read(cx);
        if !listen.shown() {
            return;
        }
        if !listen.ready() {
            return self.models.open_settings(Section::Voice, window, cx);
        }
        if listen.view(self.doc).is_some() {
            return self.models.listen.update(cx, Listen::toggle);
        }
        let selected = self.selection.filter(|s| !s.is_empty());
        let from = selected.map_or_else(|| self.first_seen(), |s| s.ordered().0);
        self.listen_from(from, cx);
    }

    pub(super) fn listen_from(&mut self, at: TextPos, cx: &mut Context<Self>) {
        self.selection = None;
        self.close_bars();
        (self.voice.free, self.voice.followed) = (false, None);
        self.keep_tab(cx);
        let doc = self.doc;
        (self.models.listen).update(cx, |l, cx| l.listen(doc, at.page, at.ch, cx));
        cx.notify();
    }

    /// Chữ đầu tiên có dòng nằm trọn trong vùng nhìn.
    fn first_seen(&self) -> TextPos {
        let top = (self.pages).anchor(self.pages.offset(self.center) - self.height() / 2.0);
        let text = self.chars(top.page);
        let below = text.and_then(|text| {
            let edge = top.y_frac.max(0.0) * 65535.0;
            let seen = |(i, b): &(usize, &[u16; 4])| {
                f64::from(b[1]) >= edge && text.chars.get(*i).is_some_and(|c| !c.is_whitespace())
            };
            text.boxes.iter().enumerate().find(seen).map(|(i, _)| i)
        });
        // Chưa có chữ để xét thì chỉ đoán: quá nửa trang đã khuất là đang xem trang sau
        let gone = text.is_some() || top.y_frac > 0.5;
        match (text, below) {
            // Trang trên chỉ còn lề dưới
            (_, None) if gone && top.page.0 + 1 < self.page_count() => TextPos {
                page: PageIx(top.page.0 + 1),
                ch: 0,
            },
            (_, at) => TextPos {
                page: top.page,
                ch: at.unwrap_or(0) as u32,
            },
        }
    }

    /// Bấm vào một câu lúc đang nghe là nghe từ câu đó.
    pub(super) fn listen_click(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.models.listen.read(cx).view(self.doc).is_none() {
            return;
        }
        if let Some(pos) = self.on_text(at) {
            self.listen_from(pos, cx);
        }
    }

    /// Nền của câu và từ đang đọc trên một trang.
    pub(super) fn voice_marks(
        &self,
        page: PageIx,
        rects: impl Fn(Selection) -> Vec<Bounds<Pixels>>,
        accent: Hsla,
        cx: &App,
    ) -> Vec<(Bounds<Pixels>, Hsla)> {
        let listen = self.models.listen.read(cx);
        let paint = listen.info().paint;
        let (Some(view), true) = (listen.view(self.doc), paint != Paint::Off) else {
            return Vec::new();
        };
        let Some(sentence) = &view.sentence else {
            return Vec::new();
        };
        let on_page = |runs: Vec<(u32, Range<u32>)>| {
            let here = runs.into_iter().filter(|(p, _)| *p == page.0);
            here.flat_map(|run| rects(selection(run)))
                .collect::<Vec<_>>()
        };
        let mut out: Vec<_> = (on_page(runs(spans(sentence))).into_iter())
            .map(|b| (b, accent.opacity(metrics::VOICE_SENTENCE)))
            .collect();
        if paint == Paint::Words {
            for word in on_page(runs(view.word_spans())) {
                let mut line = word;
                line.origin.y = word.bottom() - px(metrics::VOICE_LINE);
                line.size.height = px(metrics::VOICE_LINE);
                // Có gạch chân, nên theme Đơn sắc vẫn phân biệt được
                out.push((word, accent.opacity(metrics::VOICE_WORD)));
                out.push((line, accent));
            }
        }
        out
    }

    /// Phần của trang sẽ không được đọc, phủ mờ để biết đó không phải lỗi.
    pub(super) fn veils(
        &self,
        page: PageIx,
        whole: Bounds<Pixels>,
        cx: &App,
    ) -> Vec<Bounds<Pixels>> {
        let view = self.models.listen.read(cx).view(self.doc);
        let (Some(view), Some(text)) = (view, self.chars(page)) else {
            return Vec::new();
        };
        let Some(skipped) = view.skipped.get(&page.0) else {
            return Vec::new();
        };
        (runs(skipped.iter()).into_iter())
            .flat_map(|(_, run)| line_rects(text, run))
            .map(|r| super::marks::on_page(r, whole))
            .collect()
    }

    pub(super) fn veil_color(paper: PaperTheme) -> Hsla {
        paper_bg(paper).opacity(metrics::VOICE_VEIL)
    }

    /// Người dùng tự đi chỗ khác.
    pub(super) fn stop_following(&mut self) {
        self.voice.free = true;
    }

    /// Đưa chỗ đang đọc vào vùng nhìn khi nó xuống quá thấp. Gọi trong lúc dựng khung hình.
    pub(super) fn follow_voice(&mut self, window: &Window, cx: &mut Context<Self>) {
        let was_away = std::mem::take(&mut self.voice.away);
        let Some(view) = self.models.listen.read(cx).view(self.doc) else {
            self.voice = Voice {
                carded: self.voice.carded,
                ..Voice::default()
            };
            return;
        };
        let Some(at) = spot(&view) else { return };
        let (page, ch) = (PageIx(at.page), at.chars.start);
        let height = self.height();
        let y = self.chars(page).and_then(|text| {
            let b = text.boxes.get(ch as usize)?;
            let y_frac = f64::from(b[1]) / 65535.0;
            let at = self.pages.offset(ViewAnchor { page, y_frac });
            Some(at - (self.pages.offset(self.center) - height / 2.0))
        });
        let share = y.map(|y| y / height.max(1.0));
        let band = f64::from(metrics::VOICE_BAND.0)..f64::from(metrics::VOICE_BAND.1);
        let inside = share.is_some_and(|s| band.contains(&s));
        self.voice.away = share.is_none_or(|s| !(0.0..1.0).contains(&s));
        if self.voice.away != was_away && self.voice.free {
            // Nút "Về chỗ đang đọc" hiện ra hoặc mất đi
            Self::again(window, cx);
        }
        let moving = matches!(view.phase, Phase::Playing);
        let new = self.voice.followed != Some((page.0, ch));
        if new && inside && moving {
            // Chỗ đọc đã chạy tới nơi người dùng đang nhìn
            self.voice.free = false;
        }
        // Đang chọn chữ hay đang mở thanh nổi thì để yên trang dưới tay người dùng
        let busy = self.selecting || self.held.is_some() || self.bar || self.editing.is_some();
        if self.voice.free || busy || !new || self.glide != 0.0 || self.jump.is_some() {
            return;
        }
        self.voice.followed = Some((page.0, ch));
        if inside {
            return;
        }
        let near = share.filter(|s| (-1.0..2.0).contains(s) && !cx.reduce_motion());
        match near {
            Some(share) => self.glide = (share - f64::from(metrics::VOICE_AT)) * height,
            None => {
                // Ở xa thì tới thẳng. Trang chưa có chữ thì tới đầu trang, có chữ rồi xem lại
                let y_frac = self
                    .chars(page)
                    .and_then(|text| text.boxes.get(ch as usize))
                    .map_or(0.0, |b| f64::from(b[1]) / 65535.0);
                if self.chars(page).is_none() {
                    self.voice.followed = None;
                    self.load_text(page, cx);
                }
                let at = self.pages.offset(ViewAnchor { page, y_frac });
                let center = at + height * (0.5 - f64::from(metrics::VOICE_AT));
                self.jump = Some(Jump::Center(self.pages.anchor(center)));
            }
        }
        Self::again(window, cx);
    }

    /// Mở thẻ AI thì tiếng tạm dừng, đóng thẻ thì đọc tiếp.
    pub(super) fn hold_voice(&mut self, cx: &mut Context<Self>) {
        let open = self.card().is_some();
        if std::mem::replace(&mut self.voice.carded, open) == open {
            return;
        }
        let (listen, doc) = (self.models.listen.clone(), self.doc);
        // Đang giữa lúc dựng khung hình
        cx.defer(move |cx| listen.update(cx, |l, _| l.hold(doc, open)));
    }

    /// Nút ở thanh dưới.
    pub(super) fn listen_button(
        &self,
        view: &Entity<Self>,
        compact: bool,
        cx: &App,
    ) -> Option<AnyElement> {
        let view = view.clone();
        let listen = self.models.listen.read(cx);
        if !listen.shown() {
            return None;
        }
        let t = theme(cx);
        let (on, hover) = (listen.view(self.doc).is_some(), t.bg_hover);
        let ink = if on { t.accent } else { t.text_tertiary };
        Some(
            div()
                .id("listen")
                .test_support()
                .role(Role::Button)
                .aria_label(s::LISTEN)
                .h_row()
                .gap(px(metrics::GAP_TIGHT))
                .h(px(size::HIT_MIN))
                .px(px(space::S6))
                .rounded(px(radius::CONTROL))
                .when(on, |d| d.bg(t.accent_soft).text_color(ink))
                .hover(move |d| d.bg(hover))
                .tooltip(Tip::build(
                    s::CMD_LISTEN,
                    Some(crate::actions::keys::LISTEN),
                ))
                .on_click(move |_, window, cx| view.update(cx, |v, cx| v.listen(window, cx)))
                .child(icon(IconName::Headphones, size::ICON, ink))
                .when(!compact, |d| d.child(s::LISTEN))
                .into_any_element(),
        )
    }

    /// "Về chỗ đang đọc", khi người dùng đã cuộn đi.
    pub(super) fn listen_return(&self, cx: &Context<Self>) -> Option<Div> {
        let shown = self.voice.free && self.voice.away;
        let here = shown && self.models.listen.read(cx).view(self.doc).is_some();
        here.then(|| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(space::S12))
                .flex()
                .justify_center()
                .child(
                    crate::ui::menu::float(cx).child(
                        Button::new("listen-here", s::LISTEN_HERE)
                            .icon(IconName::Headphones)
                            .on_click(cx.listener(|this, _, _, cx| {
                                (this.voice.free, this.voice.followed) = (false, None);
                                cx.notify();
                            })),
                    ),
                )
        })
    }

    /// Dải điều khiển ngay trên thanh dưới, chỉ có khi đang nghe sách này.
    pub(super) fn player(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let listen = self.models.listen.read(cx);
        let view = listen.view(self.doc)?;
        let paint = listen.info().paint;
        let exporting = listen.exports().iter().any(|(doc, _)| *doc == self.doc);
        let t = theme(cx);
        let doc = self.doc;
        let skip = |id: &'static str, name, label, by| {
            let listen = self.models.listen.clone();
            IconButton::new(id, name, label)
                .on_click(move |_, _, cx| listen.update(cx, |l, _| l.skip(by)))
        };
        let rate = view.rate;
        let rates = {
            let models = self.models.clone();
            Button::new("listen-rate", s::rate(rate))
                .ghost()
                .on_click(move |event, _, cx| {
                    let entry = |r: &f64| {
                        let percent = (r * 100.0) as u32;
                        MenuItem::choice(*r == rate, s::rate(*r), ListenRate(percent)).into()
                    };
                    let entries = RATES.iter().map(entry).collect();
                    let at = event.position();
                    models.menus.update(cx, |m, cx| m.open(entries, at, cx));
                })
        };
        let more = {
            let models = self.models.clone();
            IconButton::new("listen-more", IconName::Ellipsis, s::MORE_ACTIONS).on_click(
                move |event, _, cx| {
                    let choice = |on, label| {
                        MenuEntry::from(MenuItem::choice(paint == on, label, ListenPaint(on)))
                    };
                    let export = if exporting {
                        MenuItem::new(IconName::X, s::STOP_EXPORT, StopExport(doc))
                    } else {
                        MenuItem::new(IconName::Download, s::EXPORT_BOOK, ExportBook(doc))
                    };
                    let entries = vec![
                        choice(Paint::Words, s::PAINT_WORDS),
                        choice(Paint::Sentence, s::PAINT_SENTENCE),
                        choice(Paint::Off, s::PAINT_OFF),
                        MenuEntry::Line,
                        export.into(),
                        MenuItem::new(IconName::Settings, s::LISTEN_SETTINGS, OpenVoiceSettings)
                            .into(),
                    ];
                    let at = event.position();
                    models.menus.update(cx, |m, cx| m.open(entries, at, cx));
                },
            )
        };
        let close = {
            let listen = self.models.listen.clone();
            IconButton::new("listen-close", IconName::X, s::LISTEN_CLOSE)
                .on_click(move |_, _, cx| listen.update(cx, |l, cx| l.close(doc, cx)))
        };
        Some(
            div()
                .id("player")
                .test_support()
                .role(Role::Group)
                .aria_label(s::LISTEN)
                .h_row()
                .flex_none()
                .gap(px(space::S8))
                .h(px(metrics::PLAYER_H))
                .px(px(space::S8))
                .bg(t.bg_chrome)
                .border_t_1()
                .border_color(t.border_subtle)
                .text(text::SMALL)
                .tabular()
                .child(
                    div()
                        .h_row()
                        .flex_none()
                        .gap(px(space::S2))
                        .child(skip("listen-back", IconName::StepBack, s::LISTEN_BACK, -1))
                        .child(self.play_button(&view, cx))
                        .child(skip(
                            "listen-next",
                            IconName::StepForward,
                            s::LISTEN_NEXT,
                            1,
                        )),
                )
                .child(self.timeline(&view, cx))
                .child(rates)
                .child(more)
                .child(close),
        )
    }

    fn play_button(&self, view: &View, cx: &Context<Self>) -> impl IntoElement + use<> {
        let t = theme(cx);
        let opening = matches!(view.phase, Phase::Opening(..)) && view.wanted;
        let waiting = opening || matches!(view.phase, Phase::Preparing { .. });
        let playing = matches!(view.phase, Phase::Playing);
        let label = if playing || waiting {
            s::LISTEN_PAUSE
        } else {
            s::LISTEN_PLAY
        };
        let (bg, ink) = if waiting {
            (t.accent_soft, t.accent)
        } else {
            (t.accent, t.accent_on)
        };
        let name = if playing {
            IconName::Pause
        } else {
            IconName::Play
        };
        let (ring, listen) = (t.focus_ring(), self.models.listen.clone());
        div()
            .id("listen-play")
            .test_support()
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .h_row()
            .flex_none()
            .justify_center()
            .size(px(metrics::PLAY))
            .rounded_full()
            .bg(bg)
            .focus_visible(move |d| d.shadow(ring))
            .tooltip(Tip::build(label, Some(crate::actions::keys::LISTEN)))
            .on_click(move |_, _, cx| listen.update(cx, Listen::toggle))
            .child(if waiting {
                spinner("listen-waiting", size::ICON, ink, cx)
            } else {
                icon(name, size::ICON, ink).into_any_element()
            })
    }

    /// Tên mục, tình trạng, và thanh thời gian của mục đang nghe.
    fn timeline(&self, view: &View, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let (past, ready, total) = view.section;
        let title = view.section_title.clone();
        let page = (view.sentence.as_ref()).map(|s| s::listen_page(s.start().0 + 1));
        let title = [title, page].into_iter().flatten().collect::<Vec<_>>();
        let title = title.join(" · ");
        let mut anyway = None;
        let state = match &view.phase {
            Phase::Opening(done, all) if *all > 0 => {
                format!("{} {done}/{all}", s::LISTEN_LOOKING)
            }
            Phase::Opening(..) => s::LISTEN_LOOKING.to_owned(),
            Phase::Preparing {
                seconds: Some(seconds),
            } if *seconds > metrics::VOICE_WAIT => {
                let listen = self.models.listen.clone();
                anyway = Some(
                    Button::new("listen-anyway", s::LISTEN_ANYWAY)
                        .ghost()
                        .height(metrics::PLAYER_LINE)
                        .on_click(move |_, _, cx| listen.update(cx, |l, _| l.play_anyway())),
                );
                format!("{}, {}", s::LISTEN_PREPARING, s::listen_wait(*seconds))
            }
            Phase::Preparing { .. } if past > 0.0 => s::LISTEN_REFILL.to_owned(),
            Phase::Preparing { .. } => s::LISTEN_PREPARING.to_owned(),
            Phase::Ready => s::LISTEN_READY.to_owned(),
            Phase::Finished => s::LISTEN_DONE.to_owned(),
            Phase::Fault(why) => s::listen_broken(why),
            Phase::Idle | Phase::Playing | Phase::Paused => {
                format!("{} / {}", s::length(past), s::length(total))
            }
        };
        let bad = matches!(view.phase, Phase::Fault(_));
        // Lý do có thể dài hơn chỗ trống
        let whole = bad.then(|| state.clone());
        let ink = if bad { t.danger } else { t.text_tertiary };
        let share = |v: f64| relative((v / total.max(1.0)).clamp(0.0, 1.0) as f32);
        let fill = |to, color| {
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(share(to))
                .rounded(px(metrics::PROGRESS_H / 2.0))
                .bg(color)
        };
        div()
            .flex_1()
            .min_w_0()
            .v_stack()
            .gap(px(space::S4))
            .px(px(space::S6))
            .child(
                div()
                    .h_row()
                    .gap(px(space::S12))
                    .h(px(metrics::PLAYER_LINE))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(t.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .id("listen-state")
                            .test_support()
                            .role(Role::Status)
                            .aria_label(state.clone())
                            .min_w_0()
                            .truncate()
                            .text_color(ink)
                            .when_some(whole, |d, why| d.tooltip(Tip::build(why, None)))
                            .child(state),
                    )
                    .children(anyway),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(metrics::PROGRESS_H))
                    .rounded(px(metrics::PROGRESS_H / 2.0))
                    .bg(t.track())
                    .child(fill(ready, t.text_tertiary.opacity(metrics::VOICE_BUFFER)))
                    .child(fill(past, t.accent)),
            )
    }
}
