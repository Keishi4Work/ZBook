//! App thử gõ tiếng Việt (phép thử S1, phiếu ở `docs/m0-checklist.md`).
//!
//! Mỗi bước nạp sẵn chữ vào ô ghi chú, người thử gõ theo, app tự so và ghi lại mọi
//! phím cùng mọi thay đổi mà editor nhận được. `$ZBOOK_IME_OUT` là đường cho bài gõ
//! tự động: app ghi chữ đang có trong ô ghi chú ra file đó.
use gpui::{prelude::*, *};
use gpui_kit::component::{
    Disableable, Root,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};
use serde_json::{Value, json};
use std::{path::PathBuf, process::Command, time::Instant};
use zorite_editor::{EditorEvent, EditorState, SyntaxStyle};

const CAU: &str = "Tiếng Việt nghiêng ngả, đường xuyên Trường Sơn";

/// Một bước thử. `san` có dấu `|` ở chỗ đặt con trỏ; `|` trong `dung` là chỗ của câu mẫu.
struct Buoc {
    ten: &'static str,
    lam: &'static str,
    go: &'static str,
    san: &'static str,
    /// `None`: gõ tự do, không so.
    dung: Option<&'static str>,
}

const BUOC: &[Buoc] = &[
    Buoc { ten: "Gõ nhanh cả câu", lam: "Gõ ở ô ghi chú, rồi gõ lại lần nữa ở ô đối chứng.", go: CAU, san: "|", dung: Some("|") },
    Buoc { ten: "Giữa chữ đậm", lam: "Con trỏ đã ở giữa cụm đậm. Gõ luôn.", go: CAU, san: "Mở đầu **in | đậm** kết thúc", dung: Some("Mở đầu **in | đậm** kết thúc") },
    Buoc { ten: "Trong tiêu đề", lam: "Con trỏ đã ở trong tiêu đề. Gõ luôn.", go: CAU, san: "# |", dung: Some("# |") },
    Buoc { ten: "Trong chữ của liên kết", lam: "Con trỏ đã ở trong liên kết. Gõ luôn.", go: CAU, san: "[xem | ngay](https://example.com)", dung: Some("[xem | ngay](https://example.com)") },
    Buoc { ten: "Chèn giữa dòng", lam: "Con trỏ đã ở giữa dòng. Gõ luôn.", go: "kỳ vọng", san: "Công thức | của biến ngẫu nhiên", dung: Some("Công thức | của biến ngẫu nhiên") },
    Buoc { ten: "Ngay sau dấu chấm", lam: "Con trỏ ở ngay sau dấu chấm. Gõ luôn, không cách.", go: "đường", san: "Hết câu.|", dung: Some("Hết câu.|") },
    Buoc { ten: "Bấm sang ô khác khi đang ghép dấu", lam: "Gõ từ dưới đây, đừng gõ cách. Khi chữ còn gạch chân, bấm chuột sang ô đối chứng. Chữ phải còn.", go: "tiếng", san: "|", dung: Some("|") },
    Buoc { ten: "Alt+Tab khi đang ghép dấu", lam: "Gõ từ dưới đây, đừng gõ cách. Khi chữ còn gạch chân, Alt+Tab sang cửa sổ khác rồi quay lại. Chữ phải còn.", go: "nghiêng", san: "|", dung: Some("|") },
    Buoc { ten: "Gõ sai rồi sửa", lam: "Cố ý gõ sai, xóa bằng Backspace, rồi gõ lại cho đúng từ dưới đây.", go: "đường xuyên", san: "|", dung: Some("|") },
    Buoc { ten: "Hoàn tác", lam: "Gõ câu dưới đây, rồi bấm Ctrl+Z tới khi ô ghi chú trống.", go: CAU, san: "|", dung: Some("") },
    Buoc { ten: "Gõ tự do hai phút", lam: "Gõ như lúc ghi chú thật. Để ý xem có trễ, giật hay nhảy con trỏ không, và ghi luôn cảm nhận vào đây.", go: "", san: "|", dung: None },
];

fn san(b: &Buoc) -> (String, usize) {
    (b.san.replace('|', ""), b.san.find('|').unwrap_or(0))
}

fn dung(b: &Buoc) -> Option<String> {
    b.dung.map(|d| d.replace('|', b.go))
}

/// Hoàn tác chỉ tính là đúng khi đã gõ gì đó: ô trống sẵn không phải là kết quả.
fn khop(b: &Buoc, chu: &str, da_go: bool) -> Option<bool> {
    dung(b).map(|d| da_go && chu.trim_end() == d.trim_end())
}

fn lenh(ten: &str, tham_so: &[&str]) -> Option<String> {
    let ra = Command::new(ten).args(tham_so).output().ok()?;
    let chu = String::from_utf8_lossy(&ra.stdout).trim().to_string();
    (!chu.is_empty()).then_some(chu)
}

fn moi_truong() -> Value {
    let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let os = os.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("").trim_matches('"').to_string();
    let bien = |ten: &str| std::env::var(ten).ok();
    json!({
        "os": os,
        "gnome_shell": lenh("gnome-shell", &["--version"]),
        "fcitx5": lenh("fcitx5", &["--version"]),
        "bo_go": lenh("fcitx5-remote", &["-n"]),
        "session": bien("XDG_SESSION_TYPE"),
        "desktop": bien("XDG_CURRENT_DESKTOP"),
        "wayland": bien("WAYLAND_DISPLAY").is_some(),
        "gtk_im_module": bien("GTK_IM_MODULE"),
        "xmodifiers": bien("XMODIFIERS"),
    })
}

/// fcitx5 trước 5.1.20 làm mất từ đang gõ khi bấm chuột: lỗi của bộ gõ, không phải của app.
fn fcitx_cu(phien_ban: &str) -> bool {
    let so: Vec<u32> = phien_ban.split('.').filter_map(|s| s.trim().parse().ok()).collect();
    so.len() == 3 && so < vec![5, 1, 20]
}

fn noi_luu() -> PathBuf {
    let nha = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| ".".into());
    let tai_ve = lenh("xdg-user-dir", &["DOWNLOAD"]).map(PathBuf::from);
    let thu_muc = tai_ve.filter(|d| d.is_dir()).unwrap_or(nha);
    let giay = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    thu_muc.join(format!("zbook-thu-go-{giay}.json"))
}

fn kieu_chu() -> SyntaxStyle {
    let nhat = rgb(0x67696F).into();
    let nhan = rgb(0x3B5BCC).into();
    let nen = rgb(0xEFEFEC).into();
    SyntaxStyle {
        block_label: None, block_label_gen: 0, block_ref_count: None, chips: None, aside: None,
        marker: nhat, code: rgb(0x1F2023).into(), code_bg: nen, link: nhan, tag: nhan, quote: nhat,
        alert_note: nhan, alert_tip: nhan, alert_important: nhan, alert_warning: nhan, alert_caution: nhan, alert_icons: None,
        rule: nhat, mark_bg: rgb(0xFFE28A).into(),
        popover_bg: rgb(0xFFFFFF).into(), popover_border: nhat, popover_fg: rgb(0x1F2023).into(), popover_hover: nen,
        popover_divider: nen, popover_danger: rgb(0xB3372F).into(),
        mono: font("monospace"), property_icon: None, pages: true, color_menu: true,
    }
}

struct ThuGo {
    editor: Entity<EditorState>,
    doi_chung: Entity<InputState>,
    buoc: usize,
    da_go: bool,
    ket_qua: Vec<Value>,
    su_kien: Vec<Value>,
    bat_dau: Instant,
    moi_truong: Value,
    file: PathBuf,
    bao: Option<String>,
    _dang_ky: Vec<Subscription>,
}

impl ThuGo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| EditorState::new(window, cx));
        editor.update(cx, |e, cx| e.set_markdown_style(kieu_chu(), cx));
        let doi_chung = cx.new(|cx| InputState::new(window, cx));
        let dang_ky = vec![
            cx.subscribe_in(&editor, window, |this, e, ev: &EditorEvent, window, cx| {
                if matches!(ev, EditorEvent::Changed) {
                    let (ghep, chu) = e.update(cx, |e, cx| (e.marked_text_range(window, cx), e.text().to_string()));
                    if let Ok(duong) = std::env::var("ZBOOK_IME_OUT") {
                        let _ = std::fs::write(duong, &chu);
                    }
                    this.da_go = true;
                    this.ghi(json!({"o": "ghi_chu", "ghep": ghep.map(|r| [r.start, r.end]), "chu": chu}));
                    cx.notify();
                }
            }),
            cx.subscribe_in(&doi_chung, window, |this, i, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::Change) {
                    let (ghep, chu) = i.update(cx, |i, cx| (i.marked_text_range(window, cx), i.value().to_string()));
                    this.ghi(json!({"o": "doi_chung", "ghep": ghep.map(|r| [r.start, r.end]), "chu": chu}));
                }
            }),
            cx.observe_keystrokes(|this, ev, _, _| {
                let k = &ev.keystroke;
                this.ghi(json!({"phim": k.key, "ctrl": k.modifiers.control, "alt": k.modifiers.alt, "shift": k.modifiers.shift}));
            }),
            cx.observe_window_activation(window, |this, window, _| {
                let co = window.is_window_active();
                this.ghi(json!({"cua_so_dang_dung": co}));
            }),
        ];
        let mut moi_truong = moi_truong();
        moi_truong["gpu"] = window.gpu_specs().map_or(Value::Null, |g| {
            json!({"ten": g.device_name, "driver": g.driver_name, "phan_mem": g.is_software_emulated})
        });
        let mut this = Self {
            editor, doi_chung, buoc: 0, da_go: false,
            ket_qua: vec![Value::Null; BUOC.len()],
            su_kien: vec![], bat_dau: Instant::now(), moi_truong, file: noi_luu(), bao: None, _dang_ky: dang_ky,
        };
        this.nap(0, window, cx);
        this
    }

    fn ghi(&mut self, mut su_kien: Value) {
        su_kien["ms"] = json!(self.bat_dau.elapsed().as_millis() as u64);
        su_kien["buoc"] = json!(self.buoc + 1);
        self.su_kien.push(su_kien);
    }

    fn nap(&mut self, buoc: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.buoc = buoc;
        self.da_go = false;
        let (chu, con_tro) = san(&BUOC[buoc]);
        // Thay cả ô để lịch sử hoàn tác bắt đầu lại từ chữ nạp sẵn.
        self.editor.update(cx, |e, cx| {
            e.set_text(chu, cx);
            e.set_cursor(con_tro, cx);
            e.focus(window, cx);
        });
        self.doi_chung.update(cx, |i, cx| i.set_value("", window, cx));
        cx.notify();
    }

    fn chot_buoc(&mut self, cx: &mut Context<Self>) {
        // Chỉ ghé lại xem thì giữ kết quả lần trước.
        if !self.da_go && !self.ket_qua[self.buoc].is_null() {
            return;
        }
        let b = &BUOC[self.buoc];
        let chu = self.editor.read(cx).text().to_string();
        self.ket_qua[self.buoc] = json!({
            "buoc": self.buoc + 1, "ten": b.ten, "dat": khop(b, &chu, self.da_go), "da_go": self.da_go,
            "chu": chu, "mong_doi": dung(b), "doi_chung": self.doi_chung.read(cx).value().to_string(),
        });
    }

    /// Trả về `false` khi không ghi được, để nút đóng không bỏ mất kết quả.
    fn luu(&mut self, cx: &mut Context<Self>) -> bool {
        self.chot_buoc(cx);
        let noi_dung = json!({"moi_truong": self.moi_truong, "ket_qua": self.ket_qua, "su_kien": self.su_kien});
        let ghi = std::fs::write(&self.file, format!("{noi_dung:#}"));
        let duoc = ghi.is_ok();
        self.bao = Some(match ghi {
            Ok(()) => format!("Đã lưu: {}", self.file.display()),
            Err(loi) => format!("Không lưu được vào {}: {loi}", self.file.display()),
        });
        cx.notify();
        duoc
    }

    fn chuyen(&mut self, buoc: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.luu(cx);
        self.nap(buoc, window, cx);
    }
}

impl Render for ThuGo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let b = &BUOC[self.buoc];
        let cuoi = self.buoc + 1 == BUOC.len();
        let chu = self.editor.read(cx).text();
        let (bao_dung, mau) = match khop(b, chu, self.da_go) {
            Some(true) => ("Đúng", rgb(0x2A7548)),
            Some(false) if self.da_go => ("Chưa khớp câu mẫu", rgb(0x8F6200)),
            Some(false) => ("Chưa gõ", rgb(0x67696F)),
            None => ("Bước này không so", rgb(0x67696F)),
        };
        let cu = self.moi_truong["fcitx5"].as_str().is_some_and(fcitx_cu);
        let nhan = |chu: &'static str| div().text_size(px(13.)).text_color(rgb(0x5C5E63)).child(chu);
        div().size_full().flex().flex_col().bg(rgb(0xFFFFFF)).text_color(rgb(0x1F2023)).text_size(px(16.))
            // GNOME trên Wayland không vẽ thanh tiêu đề cho app.
            .child(div().id("thanh").flex().items_center().justify_between().px_4().py_2().bg(rgb(0xF7F7F5))
                // Chỉ phần chữ kéo được cửa sổ: bắt cả thanh thì compositor giữ con trỏ và nút không nhận bấm.
                .child(div().id("keo").flex_1().py_1()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .child(format!("Zbook thử gõ · Bước {}/{}", self.buoc + 1, BUOC.len())))
                .child(Button::new("dong").label("Lưu và đóng").on_click(cx.listener(|this, _, _, cx| if this.luu(cx) { cx.quit() }))))
            .child(div().flex_1().min_h_0().flex().flex_col().gap_3().p_6()
                .when(cu, |d| d.child(div().p_3().rounded_md().bg(rgb(0xFFF4D6))
                    .child("fcitx5 trên máy cũ hơn 5.1.20 nên có thể mất từ khi bấm chuột lúc đang gõ dấu. Hãy cập nhật: sudo dnf upgrade fcitx5")))
                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(b.ten))
                .child(div().child(b.lam))
                .when(!b.go.is_empty(), |d| d.child(div().p_3().rounded_md().bg(rgb(0xEFEFEC)).text_size(px(18.)).child(b.go)))
                .child(nhan("Ô ghi chú"))
                .child(div().id("o-ghi-chu").h(px(if b.dung.is_some() { 110. } else { 220. })).overflow_y_scroll().p_3()
                    .rounded_md().border_1().border_color(rgb(0x83868C)).text_size(px(18.)).child(self.editor.clone()))
                .child(div().text_color(mau).font_weight(FontWeight::MEDIUM).child(bao_dung))
                .child(nhan("Ô đối chứng"))
                .child(Input::new(&self.doi_chung))
                .child(div().flex().gap_2().pt_2()
                    .child(Button::new("truoc").label("Bước trước").disabled(self.buoc == 0)
                        .on_click(cx.listener(|this, _, window, cx| this.chuyen(this.buoc.saturating_sub(1), window, cx))))
                    .child(Button::new("lai").label("Làm lại bước này")
                        .on_click(cx.listener(|this, _, window, cx| this.nap(this.buoc, window, cx))))
                    .when(!cuoi, |d| d.child(Button::new("sau").primary().label("Bước sau")
                        .on_click(cx.listener(|this, _, window, cx| this.chuyen(this.buoc + 1, window, cx)))))
                    .when(cuoi, |d| d.child(Button::new("luu").primary().label("Lưu kết quả")
                        .on_click(cx.listener(|this, _, _, cx| { this.luu(cx); })))))
                .children(self.bao.clone().map(|bao| div().text_size(px(13.)).text_color(rgb(0x5C5E63)).child(bao))))
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("Zbook thử gõ {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    gpui_platform::application().run(|cx: &mut App| {
        gpui_kit::component::init(cx);
        zorite_editor::bind_keys(cx);
        let khung = Bounds::centered(None, size(px(860.), px(700.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(khung)),
                app_id: Some("io.github.keishi4work.ZbookSpikes".into()),
                titlebar: Some(TitlebarOptions { title: Some("Zbook thử gõ".into()), ..Default::default() }),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(|cx| ThuGo::new(window, cx));
                // Đóng bằng Alt+F4 hay từ Overview cũng phải giữ kết quả.
                let khi_dong = view.clone();
                window.on_window_should_close(cx, move |_, cx| khi_dong.update(cx, |this, cx| this.luu(cx)));
                window.activate_window();
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
        .detach_and_log_err(cx);
    });
}

#[cfg(test)]
mod tests {
    // Không dùng `super::*`: nó kéo theo macro `test` của gpui.
    use super::{BUOC, fcitx_cu, khop, san};

    #[test]
    fn cau_mau_dat_dung_cho() {
        let b = &BUOC[1];
        let (chu, con_tro) = san(b);
        let go_xong = format!("{}{}{}", &chu[..con_tro], b.go, &chu[con_tro..]);
        assert_eq!(khop(b, &go_xong, true), Some(true));
        assert_eq!(khop(b, &chu, true), Some(false));
    }

    #[test]
    fn hoan_tac_can_da_go() {
        let b = BUOC.iter().find(|b| b.ten == "Hoàn tác").unwrap();
        assert_eq!(khop(b, "", false), Some(false));
        assert_eq!(khop(b, "", true), Some(true));
    }

    #[test]
    fn nhan_ra_fcitx_cu() {
        assert!(fcitx_cu("5.1.7"));
        assert!(!fcitx_cu("5.1.20"));
        assert!(!fcitx_cu("5.1.21"));
    }
}
