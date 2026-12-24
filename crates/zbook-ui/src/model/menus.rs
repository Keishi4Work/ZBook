//! Nhờ khung mở menu từ bất cứ view nào: nội dung pane, bảng tìm, thanh dưới.

use crate::ui::menu::MenuEntry;
use gpui::{Context, EventEmitter, Pixels, Point};
use std::cell::RefCell;

#[derive(Default)]
pub struct Menus;

pub struct OpenMenu {
    /// Người nhận lấy ra dùng: action không chép được.
    pub entries: RefCell<Vec<MenuEntry>>,
    pub at: Point<Pixels>,
}

impl EventEmitter<OpenMenu> for Menus {}

impl Menus {
    /// `at` là góc trên trái của menu; khung tự lùi vào trong cửa sổ.
    pub fn open(&mut self, entries: Vec<MenuEntry>, at: Point<Pixels>, cx: &mut Context<Self>) {
        cx.emit(OpenMenu {
            entries: RefCell::new(entries),
            at,
        });
    }
}
