//! Chọn card đồ họa để làm giọng, và chừa chỗ cho AI vì hai bên dùng chung VRAM.

use super::{Inner, lock};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use zbook_ai::server::{GpuDevice, discrete_device, parse_devices};
use zbook_audio::voice::Gpu;
use zbook_audio::worker::{Card, Cards, Room};
use zbook_platform::proc::{self, Priority};
use zbook_ui::strings;

/// MiB phải còn trống. Đo trên GTX 1650 Ti: tốn 270 đến 310; phần dư cho câu dài và cho màn hình.
const NEED: u64 = 450;
/// Driver treo thì coi như không có card.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

/// Đang làm giọng bằng gì. Trống khi chưa làm câu nào.
#[derive(Default)]
pub struct Running(pub Option<String>);

/// Tự tìm card cho một cuốn sách.
pub struct Finder {
    inner: Arc<Inner>,
    /// Tên card đang dùng, và phần đã chừa cho AI lúc chọn nó.
    on: Option<(String, u64)>,
}

impl Finder {
    pub fn new(inner: Arc<Inner>) -> Self {
        Self { inner, on: None }
    }

    fn to_come(&self) -> u64 {
        self.inner.vram_to_come.get().map_or(0, |ask| ask())
    }

    fn say(&self, runs: String, log: Option<&str>) {
        let was = lock(&self.inner.running).0.replace(runs.clone());
        // Giao diện cũng đọc `running`: buông khóa rồi mới ghi đĩa
        if was.as_ref() != Some(&runs) {
            self.inner.log.line(log.unwrap_or(&runs));
            self.inner.changed();
        }
    }
}

impl Cards for Finder {
    fn find(&mut self) -> Room {
        // Hỏi AI trước rồi mới đo: AI nạp xong ở giữa thì chỉ là chừa dư
        let to_come = self.to_come();
        // Chỉ `llama-server` liệt kê được card kèm VRAM còn trống
        let devices = crate::ai::server_binary().map(|server| devices(&server));
        let room = match &devices {
            Some(Some(devices)) => choose(devices, nvidia_free, to_come),
            // Driver chưa trả lời, như lúc máy vừa ngủ dậy
            Some(None) => Room::Later,
            None => Room::Never,
        };
        self.on = None;
        match &room {
            Room::On(card) => {
                self.on = Some((card.name.clone(), to_come));
                self.say(strings::voice_on(&card.name), None);
            }
            Room::Later => self.say(
                strings::VOICE_NO_ROOM.into(),
                Some(&format!(
                    "{} (AI còn cần {to_come} MiB; {devices:?})",
                    strings::VOICE_NO_ROOM
                )),
            ),
            Room::Never => self.say(strings::VOICE_ON_CPU.into(), None),
        }
        room
    }

    fn keep(&mut self) -> bool {
        let Some((name, reserved)) = &self.on else {
            return true;
        };
        // Đọc thử hay cuốn khác có thể vừa ghi dòng của nó
        self.say(strings::voice_on(name), None);
        self.to_come() <= *reserved
    }

    fn lost(&mut self, why: &str) {
        self.on = None;
        let line = format!("{} {why}", strings::VOICE_CARD_FAILED);
        self.say(strings::VOICE_CARD_FAILED.into(), Some(&line));
    }
}

/// Người thử chỉ định card bằng biến môi trường: không soát gì.
pub struct Fixed(pub Gpu);

impl Cards for Fixed {
    fn find(&mut self) -> Room {
        Room::On(Card {
            gpu: self.0,
            name: String::new(),
        })
    }

    fn keep(&mut self) -> bool {
        true
    }

    fn lost(&mut self, why: &str) {
        eprintln!("nghe sách: bỏ {}: {why}", self.0);
    }
}

/// `free`: MiB còn trống của card có tên này theo nguồn thứ hai, nếu biết.
fn choose(devices: &[GpuDevice], free: impl Fn(&str) -> Option<u64>, to_come: u64) -> Room {
    // GPU tích hợp của máy chuẩn chậm hơn cả CPU, lại còn phải vẽ màn hình
    let Some((index, device)) = discrete_device(devices) else {
        return Room::Never;
    };
    if device.total_mib < NEED + to_come {
        return Room::Never;
    }
    let left = free(&device.name).map_or(device.free_mib, |mib| mib.min(device.free_mib));
    if left < NEED + to_come {
        return Room::Later;
    }
    Room::On(Card {
        gpu: Gpu {
            index: index as i32,
            split: true,
        },
        name: device.name.clone(),
    })
}

/// Thứ tự card ở đây trùng với `libaudiocpp`, vì cả hai liệt kê bằng ggml. Tiến trình làm giọng soát lại theo tên.
/// `None`: không hỏi được.
fn devices(server: &Path) -> Option<Vec<GpuDevice>> {
    let mut cmd = Command::new(server);
    cmd.arg("--list-devices");
    let text = output(cmd).filter(|text| text.contains("Available devices"))?;
    Some(parse_devices(&text))
}

/// Mỗi card NVIDIA: tên, MiB đang dùng, MiB còn trống.
pub fn nvidia() -> Vec<(String, u64, u64)> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,memory.used,memory.free",
        "--format=csv,noheader,nounits",
    ]);
    output(cmd).map_or(Vec::new(), |text| smi(&text))
}

fn smi(text: &str) -> Vec<(String, u64, u64)> {
    let one = |line: &str| {
        let mut parts = line.rsplitn(3, ',').map(str::trim);
        let (free, used) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        Some((parts.next()?.to_owned(), used, free))
    };
    text.lines().filter_map(one).collect()
}

fn nvidia_free(name: &str) -> Option<u64> {
    // Vài máy Windows ghi tên không có chữ "NVIDIA"
    let same = |n: &str| n.trim_start_matches("NVIDIA ") == name.trim_start_matches("NVIDIA ");
    let all = nvidia();
    all.iter().filter(|c| same(&c.0)).map(|c| c.2).min()
}

fn output(mut cmd: Command) -> Option<String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = proc::spawn(cmd, Priority::Normal).ok()?;
    let mut pipe = child.stdout.take()?;
    let (tx, rx) = flume::bounded(1);
    let read = move || {
        let mut text = String::new();
        let _ = tx.send(pipe.read_to_string(&mut text).map(|_| text));
    };
    let started = std::thread::Builder::new().name("card".into()).spawn(read);
    let text = started
        .ok()
        .and_then(|_| rx.recv_timeout(ANSWER_WITHIN).ok());
    let _ = child.kill();
    let _ = child.wait();
    text?.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Đúng hai card trên máy của Keishi.
    fn laptop(free: u64) -> Vec<GpuDevice> {
        parse_devices(&format!(
            "Available devices:\n  Vulkan0: AMD Radeon Graphics (RADV RENOIR) (16000 MiB, 15000 MiB free)\n  \
             Vulkan1: NVIDIA GeForce GTX 1650 Ti (4096 MiB, {free} MiB free)\n"
        ))
    }

    fn pick(free: u64, smi: Option<u64>, to_come: u64) -> Option<String> {
        match choose(&laptop(free), |_| smi, to_come) {
            Room::On(card) => Some(format!("{} {}", card.gpu, card.name)),
            Room::Later => None,
            Room::Never => Some("không bao giờ".into()),
        }
    }

    #[test]
    fn the_discrete_card_is_used_only_with_room_for_the_ai() {
        let on = Some("gpu1+cpu NVIDIA GeForce GTX 1650 Ti".to_owned());
        assert_eq!(pick(3900, None, 0), on);
        // AI sắp nạp 3,3 GB thì vẫn vừa cả hai
        assert_eq!(pick(3900, None, 3379), on);
        // AI đã nạp
        assert_eq!(pick(600, None, 0), on);
        assert_eq!(pick(400, None, 0), None);
        // Driver báo trống nhiều nhưng `nvidia-smi` thì không
        assert_eq!(pick(3900, Some(300), 0), None);
        assert_eq!(pick(3900, None, 5000), Some("không bao giờ".into()));
        assert_eq!(choose(&laptop(3900)[..1], |_| None, 0), Room::Never);
        assert_eq!(choose(&[], |_| None, 0), Room::Never);
    }

    #[test]
    fn nvidia_smi_lines() {
        let text = "NVIDIA GeForce GTX 1650 Ti, 3310, 640\n[N/A], [N/A], [N/A]\n";
        let one = ("NVIDIA GeForce GTX 1650 Ti".to_owned(), 3310, 640);
        assert_eq!(smi(text), [one]);
    }
}
