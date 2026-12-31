//! Đọc thử một câu bằng từng giọng, ở luồng và tiến trình riêng.

use std::sync::Arc;
use std::time::Duration;
use zbook_audio::player::Player;
use zbook_audio::voice::Speech;
use zbook_audio::worker::{Mouth, RemoteMouth};
use zbook_ui::listen::any_reader;

const TEXT: &str = "Xin chào, tôi sẽ đọc sách cho bạn nghe. I can also read English, \
                    kể cả khi hai thứ tiếng nằm chung một câu.";
const ENGLISH: &str = "Hello, I will read your English books to you. When a sentence is long, I pause at the comma, \
                       and then I go on.";
/// Giữ tiến trình giọng chừng này sau câu cuối, vì người dùng thường nghe thử vài giọng liền nhau.
const KEEP: Duration = Duration::from_secs(30);
const TICK: Duration = Duration::from_millis(50);

pub enum Say {
    Read(String),
    Stop,
}

/// Báo giọng nào đang đọc thử, và vì sao hỏng.
pub type Tell = Box<dyn Fn(Option<&str>, Option<String>) + Send>;

/// Chạy tới khi không ai gửi gì nữa, hoặc rảnh quá lâu.
pub fn run(inbox: &flume::Receiver<Say>, mouth: impl FnOnce() -> RemoteMouth, tell: &Tell) {
    let mut mouth = mouth();
    let player = match Player::start(1.0) {
        Ok(player) => player,
        Err(e) => return tell(None, Some(format!("{e:#}"))),
    };
    let mut next = inbox.recv_timeout(KEEP).ok();
    while let Some(say) = next.take() {
        // Bấm nhanh qua vài giọng thì chỉ giọng cuối đáng làm
        let say = inbox.drain().last().unwrap_or(say);
        player.clear();
        if let Say::Read(id) = say {
            tell(Some(&id), None);
            let reader = any_reader(&id);
            let text = if reader.is_english() { ENGLISH } else { TEXT };
            let words: Vec<&str> = text.split_whitespace().collect();
            let made = mouth.speak(&words, &reader.voice);
            if inbox.is_empty() {
                match made {
                    Ok(frames) => {
                        let speech = Speech {
                            frames,
                            marks: None,
                        };
                        player.push(0, Arc::new(speech), 0);
                        player.finish();
                        player.play(true);
                        next = listen(inbox, &player, tell);
                    }
                    Err(e) => tell(None, Some(format!("{e:#}"))),
                }
            }
        }
        if next.is_none() {
            next = inbox.recv_timeout(KEEP).ok();
        }
    }
}

/// Chờ đọc hết câu, hoặc tới khi có lời nhắn mới.
fn listen(inbox: &flume::Receiver<Say>, player: &Player, tell: &Tell) -> Option<Say> {
    loop {
        match inbox.recv_timeout(TICK) {
            Ok(say) => {
                if matches!(say, Say::Stop) {
                    player.clear();
                }
                return Some(say);
            }
            Err(flume::RecvTimeoutError::Disconnected) => return None,
            Err(flume::RecvTimeoutError::Timeout) => {}
        }
        let fault = player.take_fault();
        if fault.is_some() || player.state().done {
            tell(None, fault);
            return None;
        }
    }
}
