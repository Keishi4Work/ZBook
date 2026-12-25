//! Chất gỗ của theme Gỗ: ảnh vân cộng cạnh vát và bóng. Theme khác thì mọi hàm ở đây không vẽ gì, nên view cứ gọi.

use crate::assets::wood as image;
use crate::theme::{metrics, theme};
use gpui::{
    App, Background, BoxShadow, Corners, Hsla, Img, IntoElement, ObjectFit, ParentElement, Styled,
    StyledImage, div, img, linear_color_stop, linear_gradient, point, prelude::FluentBuilder, px,
    transparent_black,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wood {
    /// Ván đứng: sidebar, cột mục của Cài đặt.
    Panel,
    /// Thanh ngang trên cùng của cửa sổ.
    Beam,
    /// Dải tab, thanh dưới, mép kệ. Cùng khúc gỗ với `Beam` nhưng lấy đoạn khác, để hai thanh sát nhau không trùng vân.
    Strip,
    /// Ván nổi sáng màu: thẻ project.
    Board,
    /// Mặt bàn: sau trang PDF, nền trang chủ, lưng kệ.
    Desk,
    /// Chỗ đọc và viết chữ: chỉ thoáng thấy vân, để mắt không vướng.
    Leaf,
}

/// Tấm gỗ nằm dưới nội dung. Phần tử cha phải là `relative`, và gọi trước các con khác.
pub fn wood(part: Wood, cx: &App) -> Option<impl IntoElement + use<>> {
    wood_cut(part, Corners::default(), cx)
}

/// Như [`wood`], cắt góc theo phần tử cha: GPUI không cắt con theo góc bo của cha.
pub fn wood_cut(part: Wood, corners: Corners<f32>, cx: &App) -> Option<impl IntoElement + use<>> {
    let t = theme(cx);
    if !t.wood {
        return None;
    }
    let (shine, shade) = (shine(t.text_primary), shade(t.bg_sunken));
    let line = || div().absolute().bg(shine);
    let fall = |angle: f32| {
        div().absolute().bg(linear_gradient(
            angle,
            linear_color_stop(shade, 0.0),
            linear_color_stop(transparent_black(), 1.0),
        ))
    };
    Some(
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .child(grain(part, corners))
            .map(|d| match part {
                // Nằm dưới thanh tiêu đề và lõm hơn: bóng đổ ở mép trên, cạnh phải khuất sáng
                Wood::Panel => d
                    .child(
                        fall(180.0)
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(metrics::WOOD_FALL)),
                    )
                    .child(
                        fall(270.0)
                            .right_0()
                            .top_0()
                            .bottom_0()
                            .w(px(metrics::WOOD_BEVEL)),
                    ),
                Wood::Beam | Wood::Strip => d
                    .child(line().top_0().left_0().right_0().h(px(metrics::HAIRLINE)))
                    .child(
                        fall(0.0)
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(px(metrics::WOOD_BEVEL)),
                    ),
                Wood::Board => d.child(line().top_0().left_0().right_0().h(px(metrics::HAIRLINE))),
                Wood::Desk | Wood::Leaf => d.child(
                    fall(180.0)
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(metrics::WOOD_FALL)),
                ),
            }),
    )
}

/// Riêng ảnh vân, không phụ thuộc theme đang dùng: cho hình mẫu trong Cài đặt.
pub fn grain(part: Wood, corners: Corners<f32>) -> Img {
    let (path, width, height, left) = match part {
        Wood::Panel => (image::PANEL, metrics::WOOD_PANEL_W, None, 0.0),
        Wood::Beam => (image::BEAM, metrics::WOOD_BEAM_W, None, 0.0),
        Wood::Strip => (
            image::BEAM,
            metrics::WOOD_BEAM_W,
            None,
            metrics::WOOD_STRIP_X,
        ),
        Wood::Board => (image::BOARD, metrics::WOOD_BOARD_W, None, 0.0),
        Wood::Desk | Wood::Leaf => (
            image::DESK,
            metrics::WOOD_DESK.0,
            Some(metrics::WOOD_DESK.1),
            0.0,
        ),
    };
    // Ảnh chỉ giãn dọc theo thớ, nên đổi cỡ cửa sổ không làm nhòe vân
    img(path)
        .absolute()
        .top_0()
        .left(px(left))
        .w(px(width))
        .min_w_full()
        .map(|d| match height {
            Some(h) => d.h(px(h)).min_h_full(),
            None => d.h_full(),
        })
        .rounded_tl(px(corners.top_left))
        .rounded_tr(px(corners.top_right))
        .rounded_bl(px(corners.bottom_left))
        .rounded_br(px(corners.bottom_right))
        .object_fit(ObjectFit::Fill)
        .when(part == Wood::Leaf, |d| d.opacity(metrics::WOOD_LEAF))
}

/// Cạnh gỗ bắt sáng.
fn shine(ink: Hsla) -> Hsla {
    ink.opacity(metrics::WOOD_SHINE)
}

/// Bóng trong khe.
fn shade(dark: Hsla) -> Hsla {
    Hsla { l: 0.0, ..dark }.opacity(metrics::WOOD_SHADE)
}

/// Rãnh khoét vào gỗ: ô tìm, công tắc.
pub fn carved(cx: &App) -> Vec<BoxShadow> {
    let t = theme(cx);
    if !t.wood {
        return Vec::new();
    }
    let edge = |y: f32, blur: f32, color| BoxShadow {
        color,
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    };
    vec![
        // Mép dưới hắt sáng
        edge(1.0, 0.0, shine(t.text_primary)),
        BoxShadow {
            inset: true,
            ..edge(1.0, 3.0, shade(t.bg_sunken))
        },
    ]
}

/// Vật đặt trên gỗ: trang sách, bìa, thẻ.
pub fn resting(cx: &App) -> Vec<BoxShadow> {
    let t = theme(cx);
    if !t.wood {
        return Vec::new();
    }
    let (y, blur) = metrics::WOOD_REST;
    vec![BoxShadow {
        color: shade(t.bg_sunken),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }]
}

/// Sách đứng cạnh nhau: bóng đổ sang phải, không phủ lên cuốn bên trái.
pub fn standing(cx: &App) -> Vec<BoxShadow> {
    let mut shadows = resting(cx);
    for shadow in &mut shadows {
        shadow.offset = point(px(metrics::WOOD_STAND.0), px(0.));
        shadow.blur_radius = px(metrics::WOOD_STAND.1);
    }
    shadows
}

/// Mặt nút: hơi cong, sáng ở trên. Theme khác thì phẳng.
pub fn rounded_face(color: Hsla, cx: &App) -> Background {
    let t = theme(cx);
    if !t.wood || color.a == 0.0 {
        return color.into();
    }
    linear_gradient(
        180.0,
        linear_color_stop(color.blend(t.text_primary.opacity(metrics::WOOD_FACE)), 0.0),
        linear_color_stop(
            color.blend(shade(t.bg_sunken).opacity(metrics::WOOD_FACE)),
            1.0,
        ),
    )
}
