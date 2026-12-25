//! Màu, cỡ chữ và chữ trên menu của trình soạn, lấy từ token và `strings`.

use crate::assets::icon_path;
use crate::strings as s;
use crate::theme::Colors;
use crate::theme::metrics;
use crate::theme::tokens::{font, radius, text};
use crate::theme::{IconName, TextStep};
use gpui::{FontWeight, Hsla, UnderlineStyle, px};
use std::rc::Rc;
use zbook_core::anchor::parse_link;
use zorite_editor::{
    AsideStyle, Chip, ChipStyle, DiagnosticStyle, Labels, SyntaxStyle, TypeScale, set_type_scale,
};

/// Tỷ lệ của các cỡ tiêu đề và dòng so với cỡ chữ ghi chú, vì cỡ này người dùng đổi được.
fn of(step: TextStep) -> f32 {
    step.size / text::NOTE_BODY.size
}

pub fn scale() -> TypeScale {
    let base = text::NOTE_BODY;
    TypeScale {
        line_height: base.line / base.size,
        headings: [
            of(text::NOTE_H1),
            of(text::NOTE_H2),
            of(text::NOTE_H3),
            1.0,
            1.0,
            1.0,
        ],
    }
}

pub fn init() {
    set_type_scale(scale());
}

/// Cụm lệch với tài liệu trong đoạn vừa kiểm tra.
pub fn wrong_words(t: &Colors) -> DiagnosticStyle {
    DiagnosticStyle {
        color: None,
        underline: Some(UnderlineStyle {
            thickness: px(metrics::FOCUS_UNDER),
            color: Some(t.warning),
            wavy: false,
        }),
    }
}

/// Các PDF mà chip nguồn tới được.
#[derive(Clone, Default, PartialEq)]
pub struct Sources {
    /// `None`: chưa biết, coi như còn đủ.
    known: Option<Rc<Vec<[u8; 8]>>>,
    generation: u64,
}

impl Sources {
    /// `false`: không có gì đổi.
    pub fn update(&mut self, known: Option<Vec<[u8; 8]>>) -> bool {
        if self.known.as_deref() == known.as_ref() {
            return false;
        }
        self.known = known.map(Rc::new);
        self.generation += 1;
        true
    }

    fn chips(&self, t: &Colors) -> ChipStyle {
        let known = self.known.clone();
        let chip = |color: Hsla, bg: Hsla, strike: bool| Chip { color, bg, strike };
        let live = chip(t.kind_pdf, t.kind_pdf.opacity(metrics::CHIP_TINT), false);
        let gone = chip(t.text_tertiary, t.bg_hover, true);
        ChipStyle {
            of: Rc::new(move |url| {
                let target = parse_link(url)?;
                let lost = (known.as_ref()).is_some_and(|k| !k.contains(&target.doc_prefix));
                Some(if lost { gone } else { live })
            }),
            generation: self.generation,
            font: gpui::Font {
                weight: FontWeight::MEDIUM,
                ..gpui::font(font::UI)
            },
            scale: of(text::LABEL),
            radius: radius::ROW,
        }
    }
}

pub fn syntax(t: &Colors, sources: &Sources) -> SyntaxStyle {
    SyntaxStyle {
        marker: t.text_tertiary,
        code: t.text_primary,
        code_bg: t.bg_sunken,
        link: t.accent,
        tag: t.accent,
        quote: t.text_secondary,
        alert_note: t.accent,
        alert_tip: t.success,
        alert_important: t.kind_note,
        alert_warning: t.warning,
        alert_caution: t.danger,
        alert_icons: None,
        rule: t.border_control,
        mark_bg: t.match_bg,
        block_label: None,
        block_label_gen: 0,
        block_ref_count: None,
        popover_bg: t.bg_raised,
        popover_border: t.border_subtle,
        popover_fg: t.text_primary,
        popover_hover: t.bg_hover,
        popover_divider: t.border_subtle,
        popover_danger: t.danger,
        mono: gpui::font(font::CODE),
        property_icon: None,
        // Zbook không có trang wiki, thẻ hay bảng thuộc tính (05 mục 4.4)
        pages: false,
        color_menu: false,
        chips: Some(sources.chips(t)),
        aside: Some(AsideStyle {
            bg: t.bg_sunken,
            icon: icon_path(IconName::BookA, metrics::ICON_SM),
            title_weight: FontWeight::MEDIUM,
            title_scale: of(text::LABEL),
            body_scale: of(metrics::NOTE_AI),
            radius: radius::CARD,
        }),
    }
}

pub fn labels() -> Labels {
    Labels {
        cut: s::CUT.into(),
        copy: s::COPY.into(),
        copy_as_markdown: s::COPY_MARKDOWN.into(),
        paste: s::PASTE.into(),
        code_copy: s::COPY.into(),
        math_copy: s::COPY.into(),
        turn_into: s::TURN_INTO.into(),
        text: s::BLOCK_TEXT.into(),
        heading_1: s::HEADING_1.into(),
        heading_2: s::HEADING_2.into(),
        heading_3: s::HEADING_3.into(),
        bulleted_list: s::BULLETS.into(),
        numbered_list: s::NUMBERS.into(),
        todo: s::TODO.into(),
        quote: s::QUOTE.into(),
        callout: s::CALLOUT.into(),
        code_block: s::CODE.into(),
        math_block: s::MATH.into(),
        insert_row_above: s::ROW_ABOVE.into(),
        insert_row_below: s::ROW_BELOW.into(),
        duplicate_row: s::ROW_COPY.into(),
        insert_column_left: s::COLUMN_LEFT.into(),
        insert_column_right: s::COLUMN_RIGHT.into(),
        align_left: s::ALIGN_LEFT.into(),
        align_center: s::ALIGN_CENTER.into(),
        align_right: s::ALIGN_RIGHT.into(),
        grid_style: s::TABLE_GRID.into(),
        striped_style: s::TABLE_STRIPED.into(),
        header_style: s::TABLE_HEADER.into(),
        minimal_style: s::TABLE_MINIMAL.into(),
        delete_row: s::ROW_DELETE.into(),
        delete_column: s::COLUMN_DELETE.into(),
        delete_table: s::TABLE_DELETE.into(),
        edit_properties: s::PROPERTIES_EDIT.into(),
        delete_property: s::PROPERTY_DELETE.into(),
        delete_image: s::IMAGE_DELETE.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_out_of_the_project_is_struck_out() {
        let t = Colors::light();
        let url = |doc: u8| format!("zbook://doc/{doc:016x}?p=3");
        let prefix = |doc: u8| [0, 0, 0, 0, 0, 0, 0, doc];
        let mut sources = Sources::default();
        let struck = |s: &Sources, url: &str| (s.chips(&t).of)(url).map(|chip| chip.strike);
        // Chưa đọc xong project thì chưa kết luận gì
        assert_eq!(struck(&sources, &url(1)), Some(false));
        assert!(sources.update(Some(vec![prefix(1), prefix(2)])));
        assert_eq!(struck(&sources, &url(1)), Some(false));
        assert_eq!(struck(&sources, &url(3)), Some(true));
        let before = sources.chips(&t).generation;
        assert!(!sources.update(Some(vec![prefix(1), prefix(2)])));
        assert!(sources.update(Some(vec![prefix(2)])));
        assert_eq!(struck(&sources, &url(1)), Some(true));
        assert_ne!(sources.chips(&t).generation, before);
        for other in ["https://a.b", "zbook://doc/hỏng?p=1", ""] {
            assert_eq!(struck(&sources, other), None, "{other}");
        }
    }
}
