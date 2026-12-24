//! Thứ chỉ hệ điều hành biết.

use gpui::App;

/// Theo "Show animations in Windows". Gọi lại mỗi khi cửa sổ được kích hoạt, vì người dùng đổi nó ở
/// app Settings của Windows. Hệ khác: giữ nguyên những gì GPUI biết.
pub fn follow_reduced_motion(cx: &mut App) {
    if let Some(reduce) = reduced_motion() {
        cx.set_reduce_motion(reduce);
    }
}

#[cfg(windows)]
fn reduced_motion() -> Option<bool> {
    use windows::Win32::Foundation::FALSE;
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut animate = FALSE;
    // SAFETY: SPI_GETCLIENTAREAANIMATION ghi đúng một BOOL vào con trỏ, và `animate` sống hết lệnh gọi
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animate).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.ok().map(|()| !animate.as_bool())
}

#[cfg(not(windows))]
fn reduced_motion() -> Option<bool> {
    None
}
