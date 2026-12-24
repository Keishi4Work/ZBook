//! Hệ điều hành xin app thoát: đăng xuất, tắt máy, `kill`. Phải thoát như bấm nút đóng, để chữ đang gõ kịp xuống đĩa.

use std::io;
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

/// Dài hơn thời gian app cần để lưu xong.
#[cfg(target_os = "linux")]
const GRACE: Duration = Duration::from_secs(5);

/// Gọi `ask` một lần khi có tín hiệu thoát. Phải gọi trước khi tạo luồng đầu tiên: luồng tạo trước đó vẫn chết ngay
/// theo cách mặc định. Trong [`GRACE`] sau đó mọi tín hiệu bị bỏ qua, vì lúc đăng xuất SIGTERM và SIGHUP thường tới
/// liền nhau; hết hạn thì tín hiệu giết app như thường, phòng khi app kẹt.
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
            ask();
            let until = Instant::now() + GRACE;
            while let Some(left) = until.checked_duration_since(Instant::now()) {
                // SAFETY: số 0 là giá trị hợp lệ của mọi trường.
                let mut wait = unsafe { std::mem::zeroed::<libc::timespec>() };
                wait.tv_sec = left.as_secs() as _;
                wait.tv_nsec = left.subsec_nanos() as _;
                // SAFETY: các con trỏ trỏ tới biến còn sống; không cần biết ai gửi nên con trỏ giữa là null.
                unsafe { libc::sigtimedwait(&signals, std::ptr::null_mut(), &wait) };
            }
            let _ = mask(libc::SIG_UNBLOCK, &signals);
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
