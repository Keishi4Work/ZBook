use super::{SettingsView, hint, part};
use crate::actions::{LIST, ListConfirm, ListDown, ListUp};
use crate::ai::{AiInfo, AiState, Download, Loading, ModelFile};
use crate::model::ai::Ai;
use crate::strings as s;
use crate::theme::tokens::{radius, size, space, text};
use crate::theme::{IconName, StyledExt, metrics, theme};
use crate::ui::menu::{MenuEntry, MenuItem, Shut, float, menu_list};
use crate::ui::{Button, IconButton, Tone, icon, progress, spinner, switch, tag};
use gpui::{
    Anchor, AnyElement, App, ClickEvent, Context, Div, InteractiveElement, IntoElement,
    MouseDownEvent, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::Role, anchored, deferred, div, prelude::FluentBuilder, px,
};
use zbook_ai::model::{ModelProfile, models};

/// Menu "…" của một model.
pub(super) struct Menu {
    model: String,
    /// Dòng đang sáng. Giữ tên việc chứ không giữ số thứ tự: model có thể đổi giữa lúc menu mở, danh sách ngắn đi.
    on: More,
}

/// Một dòng trong menu đó.
#[derive(Clone, Copy, PartialEq)]
enum More {
    Restart,
    Folder,
    Remove,
}

impl More {
    fn of(used: bool) -> &'static [Self] {
        match used {
            true => &[Self::Restart, Self::Folder, Self::Remove],
            false => &[Self::Folder, Self::Remove],
        }
    }
}

/// Công tắc, kèm tên và một dòng nói rõ nó làm gì.
fn toggle(
    id: &'static str,
    (label, about): (&'static str, &'static str),
    on: bool,
    turn: impl Fn(bool, &mut App) + 'static,
    cx: &App,
) -> Div {
    div()
        .h_row()
        .gap(px(space::S16))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .v_stack()
                .gap(px(space::S2))
                .child(div().medium().child(label))
                .child(hint(about, cx)),
        )
        .child(switch(id, label, on, cx, move |on, _, cx| turn(on, cx)))
}

impl SettingsView {
    pub(super) fn ai(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let info = self.models.ai.read(cx).info().clone();
        let ai = self.models.ai.clone();
        let on = info.state != AiState::Off;
        let turn = move |on: bool, cx: &mut App| ai.update(cx, |ai, cx| ai.set_enabled(on, cx));
        let mut parts =
            vec![toggle("use-ai", (s::USE_AI, s::USE_AI_HINT), on, turn, cx).into_any_element()];
        match info.state {
            AiState::Off => {}
            AiState::NoRuntime => parts.push(hint(s::NO_RUNTIME, cx).into_any_element()),
            _ => {
                let ai = self.models.ai.clone();
                let turn =
                    move |on: bool, cx: &mut App| ai.update(cx, |ai, cx| ai.set_preload(on, cx));
                let words = (s::PRELOAD_AI, s::PRELOAD_AI_HINT);
                let preload = toggle("preload-ai", words, info.preload, turn, cx);
                parts.push(preload.into_any_element());
                parts.push(self.model(&info, cx).into_any_element());
            }
        }
        let quiet = theme(cx).text_secondary;
        parts.push(
            div()
                .h_row()
                .gap(px(space::S8))
                .child(icon(IconName::CloudOff, metrics::ICON_SM, quiet))
                .child(hint(s::AI_PRIVATE, cx))
                .into_any_element(),
        );
        parts
    }

    fn model(&self, info: &AiInfo, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let checking = info.state == AiState::Checking;
        let rows = models().iter().enumerate().map(|(i, m)| {
            let used = info.model.as_ref().filter(|file| file.id == m.id);
            let file = used.or_else(|| info.ready.iter().find(|file| file.id == m.id));
            let row = if let Some(file) = used {
                let more = self.more(i, m, file, true, cx);
                self.used(m, info, cx).child(more)
            } else if let Some(download) = info.downloads.iter().find(|d| d.id == m.id) {
                self.loading(i, m, download, cx)
            } else if let Some(file) = file {
                let more = self.more(i, m, file, false, cx);
                self.ready(i, m, cx).child(more)
            } else {
                self.spare(i, m, info.model.is_none(), cx)
            };
            let removing = file.filter(|file| self.removing.as_ref() == Some(&file.id));
            div()
                .when(i > 0, |d| d.border_t_1().border_color(t.border_subtle))
                .child(row)
                .children(removing.map(|file| self.confirm(m, file, cx)))
        });
        let pick = Button::new("pick-model", s::OWN_MODEL)
            .ghost()
            .icon(IconName::FolderOpen)
            .disabled(checking)
            .on_click(cx.listener(|this, _, _, cx| {
                this.models.ai.update(cx, |ai, cx| ai.pick_model(cx));
            }));
        let problem = self.models.ai.read(cx).problem().cloned();
        part(match info.model {
            Some(_) => s::MODEL,
            None => s::FIRST_MODEL,
        })
        .child(
            div()
                .v_stack()
                .rounded(px(radius::CARD))
                .border_1()
                .border_color(t.border_subtle)
                .overflow_hidden()
                .children(rows),
        )
        .children(checking.then(|| waiting(s::CHECKING_MODEL, cx)))
        .children(problem.map(|why| refused(why, cx)))
        // Chữ của nút thẳng hàng với các dòng trên
        .child(div().flex().ml(px(-space::S8)).child(pick))
    }

    fn used(&self, m: &ModelProfile, info: &AiInfo, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let slow = info.speed.why_slow();
        let failed = info.state == AiState::Failed;
        let (label, tone, sign) = match info.state {
            AiState::Failed => (s::AI_IS_DOWN, Tone::Bad, IconName::CircleAlert),
            _ if slow.is_some() => (s::SLOW, Tone::Warn, IconName::Gauge),
            _ => (s::IN_USE, Tone::Good, IconName::Check),
        };
        let now = slow.unwrap_or(match info.state {
            AiState::Failed => s::MODEL_FAILED,
            AiState::Starting => s::MODEL_STARTING,
            AiState::Ready => s::MODEL_UP,
            AiState::Busy => s::MODEL_BUSY,
            _ => s::MODEL_IDLE,
        });
        let place = info.model.as_ref().map(|file| {
            hint(SharedString::from(file.path.display().to_string()), cx)
                .w_full()
                .truncate()
        });
        let retry = Button::new("retry-ai", s::RETRY)
            .icon(IconName::RotateCw)
            .on_click(cx.listener(|this, _, _, cx| {
                this.models.ai.update(cx, |ai, cx| ai.retry(cx));
            }));
        row(t.accent)
            .bg(t.accent_soft)
            .child(
                about(m, Some(tag(label, tone, Some(sign), cx)))
                    .child(hint(now, cx))
                    .children(place),
            )
            .when(info.state == AiState::Starting, |d| {
                d.child(spinner("model-starting", size::ICON, t.accent, cx))
            })
            .when(failed, |d| d.child(retry))
    }

    /// Nút "…" và menu của nó.
    fn more(
        &self,
        i: usize,
        m: &'static ModelProfile,
        file: &ModelFile,
        used: bool,
        cx: &Context<Self>,
    ) -> Div {
        let open = self.menu.as_ref().filter(|menu| menu.model == m.id);
        let button = IconButton::new(("more-model", i), IconName::Ellipsis, s::MORE_ACTIONS)
            .pressed(open.is_some())
            .when(open.is_some(), IconButton::no_tip)
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                // Bấm lại nút lúc menu đang mở là để đóng nó
                if this.menu_shut.take(event) {
                    return;
                }
                let model = m.id.clone();
                (this.menu, this.removing) = (
                    Some(Menu {
                        model,
                        on: More::of(used)[0],
                    }),
                    None,
                );
                window.focus(&this.menu_focus, cx);
                cx.notify();
            }));
        let menu = open.map(|menu| self.menu(menu.on, m, file, used, cx));
        div().relative().flex_none().child(button).children(menu)
    }

    fn menu(
        &self,
        on: More,
        m: &'static ModelProfile,
        file: &ModelFile,
        used: bool,
        cx: &Context<Self>,
    ) -> Div {
        let entry = |more: &More| -> MenuEntry {
            let item = |icon, label| MenuItem::new(icon, label, ListConfirm);
            match more {
                More::Restart => item(IconName::RotateCw, s::RESTART_AI),
                More::Folder => item(IconName::FolderOpen, s::REVEAL_MODEL),
                More::Remove => {
                    let size = s::size_of_model(m.size);
                    item(IconName::Trash2, s::REMOVE_MODEL).meta(size).danger()
                }
            }
            .into()
        };
        let list = More::of(used);
        let entries: Vec<_> = list.iter().map(entry).collect();
        let place = move |on: More| list.iter().position(|more| *more == on);
        let step = move |this: &mut Self, by: usize, cx: &mut Context<Self>| {
            if let Some(menu) = &mut this.menu {
                menu.on = list[place(menu.on).map_or(0, |at| (at + by) % list.len())];
                cx.notify();
            }
        };
        let path = file.path.clone();
        let choose =
            move |this: &mut Self, more: More, window: &mut Window, cx: &mut Context<Self>| {
                this.menu = None;
                window.focus(&this.focus, cx);
                match more {
                    More::Restart => this.models.ai.update(cx, |ai, cx| ai.restart(cx)),
                    More::Folder => cx.reveal_path(&path),
                    More::Remove => this.removing = Some(m.id.clone()),
                }
                cx.notify();
            };
        let (lit, chosen, by_key) = (cx.weak_entity(), cx.weak_entity(), choose.clone());
        let rows = menu_list(
            &entries,
            place(on),
            cx,
            move |at, _, cx| {
                let light = |this: &mut Self, cx: &mut Context<Self>| {
                    if let Some(menu) = this.menu.as_mut().filter(|menu| menu.on != list[at]) {
                        menu.on = list[at];
                        cx.notify();
                    }
                };
                lit.update(cx, light).ok();
            },
            move |at, window, cx| {
                let done = chosen.update(cx, |this, cx| choose(this, list[at], window, cx));
                done.ok();
            },
        );
        let list = float(cx)
            .id("model-menu")
            .role(Role::Menu)
            .aria_label(s::MORE_ACTIONS)
            .key_context(LIST)
            .track_focus(&self.menu_focus)
            .on_action(cx.listener(move |this, _: &ListUp, _, cx| step(this, list.len() - 1, cx)))
            .on_action(cx.listener(move |this, _: &ListDown, _, cx| step(this, 1, cx)))
            .on_action(cx.listener(move |this, _: &ListConfirm, window, cx| {
                // Dòng đang sáng vừa mất khỏi menu thì Enter không làm gì
                let on = this.menu.as_ref().map(|menu| menu.on);
                if let Some(on) = on.filter(|on| list.contains(on)) {
                    by_key(this, on, window, cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                (this.menu, this.menu_shut) = (None, Shut::by(event));
                window.focus(&this.focus, cx);
                cx.notify();
            }))
            .w(px(metrics::CARD_MENU_W))
            .p(px(space::S4))
            .occlude()
            .children(rows);
        // Nổi trên khung danh sách model, vì khung đó cắt phần tràn ra ngoài
        let list = anchored().anchor(Anchor::TopRight).child(list);
        div()
            .absolute()
            .right_0()
            .bottom(px(-space::S2))
            .child(deferred(list).with_priority(1))
    }

    /// Hỏi lại trước khi xóa vài GB phải tải lại mới có.
    fn confirm(&self, m: &'static ModelProfile, file: &ModelFile, cx: &Context<Self>) -> Div {
        let t = theme(cx);
        let path = SharedString::from(file.path.display().to_string());
        let keep =
            Button::new("keep-model", s::KEEP).on_click(cx.listener(|this, _, window, cx| {
                this.removing = None;
                window.focus(&this.focus, cx);
                cx.notify();
            }));
        let remove = Button::new("remove-model", s::REMOVE_MODEL)
            .icon(IconName::Trash2)
            .color(t.danger)
            .on_click(cx.listener(|this, _, window, cx| {
                this.removing = None;
                window.focus(&this.focus, cx);
                this.models
                    .ai
                    .update(cx, |ai, cx| ai.remove_model(&m.id, cx));
                cx.notify();
            }));
        div()
            .v_stack()
            .gap(px(space::S8))
            .p(px(space::S12))
            // Thẳng hàng với tên model
            .pl(px(space::S12 + size::ICON + space::S12))
            .bg(t.bg_sunken)
            .child(
                div()
                    .v_stack()
                    .gap(px(space::S2))
                    .child(div().medium().child(s::REMOVE_MODEL_ASK))
                    .child(hint(s::freed(m.size), cx))
                    .child(hint(path, cx).w_full().truncate()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(space::S8))
                    .child(keep)
                    .child(remove),
            )
    }

    /// Model đã kiểm thử mà chưa có trên máy.
    fn spare(&self, i: usize, m: &'static ModelProfile, first: bool, cx: &Context<Self>) -> Div {
        let suggested = (m.default && first).then(|| tag(s::SUGGESTED, Tone::Plain, None, cx));
        let page = IconButton::new(("model-page", i), IconName::ExternalLink, s::DOWNLOAD_PAGE)
            .on_click(|_, _, cx| cx.open_url(&m.page));
        let get = Button::new(("get-model", i), s::get_model(m.size)).icon(IconName::Download);
        let get = if m.default && first {
            get.primary()
        } else {
            get
        };
        row(theme(cx).text_secondary)
            .child(about(m, suggested).child(hint(s::vram(m.vram_gb), cx)))
            .child(page)
            .child(get.on_click(self.ask(|ai, cx| ai.download(&m.id, cx))))
    }

    fn ready(&self, i: usize, m: &'static ModelProfile, cx: &Context<Self>) -> Div {
        let switch = Button::new(("use-model", i), s::USE_THIS_MODEL)
            .on_click(self.ask(|ai, cx| ai.switch_model(&m.id, cx)));
        row(theme(cx).text_secondary)
            .child(about(m, None).child(hint(s::HAS_FILE, cx)))
            .child(switch)
    }

    fn loading(
        &self,
        i: usize,
        m: &'static ModelProfile,
        download: &Download,
        cx: &Context<Self>,
    ) -> Div {
        let ai = self.models.ai.clone();
        let act = controls(i, download, cx, move |tap, cx| {
            ai.update(cx, |ai, cx| match tap {
                Tap::Go => ai.download(&m.id, cx),
                Tap::Pause => ai.pause_download(cx),
                Tap::Drop => ai.drop_download(&m.id, cx),
            })
        });
        let elsewhere = download.needs_folder().then(|| {
            Button::new(("move-model", i), s::OTHER_DRIVE)
                .icon(IconName::FolderOpen)
                .on_click(self.ask(|ai, cx| ai.download_elsewhere(&m.id, cx)))
        });
        row(theme(cx).text_secondary)
            .child(
                about(m, badge(download, cx))
                    .child(hint(s::download(download), cx))
                    .when(download.got > 0, |d| d.child(progress(download.part(), cx)))
                    .children(elsewhere.map(|button| div().flex().child(button))),
            )
            .child(act)
    }

    /// Nút gọi một việc của [`Ai`].
    fn ask(
        &self,
        act: impl Fn(&mut Ai, &mut Context<Ai>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let ai = self.models.ai.clone();
        move |_, _, cx| ai.update(cx, |ai, cx| act(ai, cx))
    }
}

/// Tình trạng của một lượt tải, đặt cạnh tên.
pub(super) fn badge(download: &Download, cx: &App) -> Option<Div> {
    let bad = |label, sign| Some(tag(label, Tone::Bad, Some(sign), cx));
    match &download.state {
        Loading::Running { .. } => {
            let percent = s::loading_percent(download.percent());
            Some(tag(percent, Tone::Plain, None, cx))
        }
        Loading::Offline => Some(tag(s::OFFLINE, Tone::Warn, Some(IconName::WifiOff), cx)),
        Loading::Damaged => bad(s::DAMAGED, IconName::CircleAlert),
        Loading::NoSpace { .. } => bad(s::NO_SPACE, IconName::HardDrive),
        Loading::Unwritable(_) | Loading::Failed(_) => bad(s::NOT_LOADED, IconName::CircleAlert),
        Loading::Paused | Loading::Checking => None,
    }
}

#[derive(Clone, Copy)]
pub(super) enum Tap {
    /// Tải tiếp, tải lại hoặc thử lại.
    Go,
    Pause,
    Drop,
}

/// Các nút của một lượt tải đang dở.
pub(super) fn controls(
    i: usize,
    download: &Download,
    cx: &App,
    tap: impl Fn(Tap, &mut App) + Clone + 'static,
) -> Div {
    let on = |to: Tap| {
        let tap = tap.clone();
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| tap(to, cx)
    };
    let go = |label, sign| {
        Button::new(("get-model", i), label)
            .icon(sign)
            .on_click(on(Tap::Go))
    };
    // Bỏ là mất phần đã tải: chỉ hiện khi đã dừng, và không nằm đúng chỗ nút dừng vừa bấm
    let give_up =
        IconButton::new(("drop-model", i), IconName::X, s::DROP_DOWNLOAD).on_click(on(Tap::Drop));
    let act = div().h_row().flex_none().gap(px(space::S4));
    match &download.state {
        Loading::Running { .. } | Loading::Offline => act.child(
            IconButton::new(("pause-model", i), IconName::Pause, s::PAUSE_DOWNLOAD)
                .on_click(on(Tap::Pause)),
        ),
        Loading::Checking => {
            let quiet = theme(cx).text_secondary;
            act.child(spinner("verifying-model", size::ICON, quiet, cx))
        }
        Loading::Paused => (act.child(give_up)).child(go(s::RESUME_DOWNLOAD, IconName::Play)),
        Loading::Damaged => (act.child(give_up)).child(go(s::RELOAD, IconName::RotateCw)),
        Loading::NoSpace { .. } | Loading::Unwritable(_) | Loading::Failed(_) => {
            (act.child(give_up)).child(go(s::RETRY, IconName::RotateCw))
        }
    }
}

fn row(ink: gpui::Hsla) -> Div {
    div()
        .h_row()
        .gap(px(space::S12))
        .p(px(space::S12))
        .child(icon(IconName::Cpu, size::ICON, ink))
}

fn about(m: &ModelProfile, badge: Option<Div>) -> Div {
    div().flex_1().min_w_0().v_stack().gap(px(space::S4)).child(
        div()
            .h_row()
            .gap(px(space::S8))
            .child(div().semibold().child(SharedString::from(m.name.clone())))
            .children(badge),
    )
}

fn waiting(line: &'static str, cx: &App) -> Div {
    let quiet = theme(cx).text_secondary;
    div()
        .h_row()
        .gap(px(space::S8))
        .child(spinner("checking-model", size::ICON, quiet, cx))
        .child(hint(line, cx))
}

pub(super) fn refused(why: SharedString, cx: &App) -> Div {
    let t = theme(cx);
    div()
        .p(px(space::S12))
        .rounded(px(radius::CONTROL))
        .bg(t.danger_soft)
        .text(text::LABEL)
        .text_color(t.danger)
        .child(why)
}
