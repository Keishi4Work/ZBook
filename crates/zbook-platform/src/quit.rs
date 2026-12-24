//! Hệ điều hành xin app thoát: đăng xuất, tắt máy, `kill`. Phải thoát như bấm nút đóng, để chữ đang gõ kịp xuống đĩa.

use std::io;

/// Gọi `ask` một lần khi có tín hiệu thoát. Phải gọi trước khi tạo luồng đầu tiên: luồng tạo trước đó vẫn chết ngay
/// theo cách mặc định. Tín hiệu thứ hai giết app như thường, phòng khi app đang kẹt.
///
/// Windows báo thẳng cho cửa sổ nên không cần gì ở đây.
#[cfg(target_os = "linux")]
pub fn on_request(ask: impl FnOnce() + Send + 'static) -> io::Result<()> {
    // SAFETY: `signals` được khởi tạo bằng `sigemptyset` trước khi dùng; các hàm này không giữ lại con trỏ.
    let signals = unsafe {
        let mut signals = std::mem::zeroed::<libc::sigset_t>();
        libc::sigemptyset(&mut signals);
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut signals, s);
        }
        signals
    };
    mask(libc::SIG_BLOCK, &signals)?;
    std::thread::Builder::new()
        .name("signals".into())
        .spawn(move || {
            let mut got = 0;
            // SAFETY: hai con trỏ trỏ tới biến còn sống trong suốt lời gọi.
            while unsafe { libc::sigwait(&signals, &mut got) } != 0 {}
            let _ = mask(libc::SIG_UNBLOCK, &signals);
            ask();
            loop {
                std::thread::park();
            }
        })?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn mask(how: libc::c_int, signals: &libc::sigset_t) -> io::Result<()> {
    // SAFETY: `signals` đã khởi tạo; bỏ qua mặt nạ cũ nên con trỏ cuối là null.
    match unsafe { libc::pthread_sigmask(how, signals, std::ptr::null_mut()) } {
        0 => Ok(()),
        e => Err(io::Error::from_raw_os_error(e)),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn on_request(_: impl FnOnce() + Send + 'static) -> io::Result<()> {
    Ok(())
}
