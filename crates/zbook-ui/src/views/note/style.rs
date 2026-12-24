//! Màu, cỡ chữ và chữ trên menu của trình soạn, lấy từ token và `strings`.

use crate::strings as s;
use crate::theme::Colors;
use crate::theme::metrics;
use crate::theme::tokens::{font, text};
use gpui::{UnderlineStyle, px};
use zorite_editor::{DiagnosticStyle, Labels, SyntaxStyle, TypeScale, set_type_scale};

/// Tỷ lệ của các cỡ tiêu đề và dòng so với cỡ chữ ghi chú, vì cỡ này người dùng đổi được.
pub fn scale() -> TypeScale {
    let base = text::NOTE_BODY;
    let of = |step: crate::theme::TextStep| step.size / base.size;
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

pub fn syntax(t: &Colors) -> SyntaxStyle {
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
        code_block: s::CODE_BLOCK.into(),
        math_block: s::MATH_BLOCK.into(),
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
