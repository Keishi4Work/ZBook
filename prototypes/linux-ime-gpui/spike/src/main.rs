//! Cửa sổ thử bộ gõ: trái là editor đã fork, phải là ô nhập của gpui-kit làm đối chứng.
//! Mỗi thay đổi ghi một dòng vào $SPIKE_OUT: nguồn, vùng đang ghép dấu, nội dung.
use gpui::{prelude::*, *};
use gpui_kit::component::{Root, input::{Input, InputEvent, InputState}};
use std::{fs::OpenOptions, io::Write};
use zorite_editor::{EditorEvent, EditorState, SyntaxStyle};

fn log(line: String) {
    let path = std::env::var("SPIKE_OUT").unwrap_or("/tmp/spike.log".into());
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) { let _ = writeln!(f, "{line}"); }
}
fn style() -> SyntaxStyle {
    let c = hsla(0.6, 0.5, 0.4, 1.);
    let bg = hsla(0., 0., 0.92, 1.);
    SyntaxStyle { block_label: None, block_label_gen: 0, block_ref_count: None, marker: c, code: c, code_bg: bg, link: c, tag: c,
        quote: c, alert_note: c, alert_tip: c, alert_important: c, alert_warning: c, alert_caution: c, alert_icons: None, rule: c,
        mark_bg: bg, popover_bg: bg, popover_border: c, popover_fg: c, popover_hover: bg, popover_divider: c, popover_danger: c,
        mono: font("monospace"), property_icon: None }
}
struct Spike { editor: Entity<EditorState>, input: Entity<InputState>, _s: Vec<Subscription> }
impl Render for Spike {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().bg(white()).text_color(black()).text_size(px(20.))
            .on_drop(|p: &ExternalPaths, _, _| log(format!("DROP {:?}", p.paths())))
            .child(div().id("ed").w(px(500.)).h_full().p_4().child(self.editor.clone()))
            .child(div().w(px(400.)).h_full().p_4().bg(hsla(0., 0., 0.97, 1.)).child(Input::new(&self.input)))
    }
}
fn main() {
    env_logger::init();
    gpui_platform::application().run(|cx: &mut App| {
        gpui_kit::component::init(cx);
        zorite_editor::bind_keys(cx);
        let bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(900.), px(500.)) };
        cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), app_id: Some("zbook-spike".into()), ..Default::default() }, |window, cx| {
            let text = std::env::var("SPIKE_TEXT").unwrap_or_default();
            let caret = std::env::var("SPIKE_CARET").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            let editor = cx.new(|cx| EditorState::new(window, cx).with_text(text));
            let input = cx.new(|cx| InputState::new(window, cx));
            let view = cx.new(|cx: &mut Context<Spike>| {
                let a = cx.subscribe_in(&editor, window, |_, e, ev: &EditorEvent, window, cx| if matches!(ev, EditorEvent::Changed) {
                    e.update(cx, |e, cx| { let m = e.marked_text_range(window, cx); log(format!("ED {m:?} {:?}", e.text())) })
                });
                let b = cx.subscribe_in(&input, window, |_, i, ev: &InputEvent, window, cx| if matches!(ev, InputEvent::Change) {
                    i.update(cx, |i, cx| { let m = i.marked_text_range(window, cx); log(format!("IN {m:?} {:?}", i.value())) })
                });
                Spike { editor: editor.clone(), input, _s: vec![a, b] }
            });
            editor.update(cx, |e, cx| { e.set_markdown_style(style(), cx); e.focus(window, cx); e.set_cursor(caret, cx); });
            window.activate_window();
            log("READY".into());
            cx.new(|cx| Root::new(view, window, cx))
        }).detach();
    });
}
