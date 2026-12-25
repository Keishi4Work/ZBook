//! Tải model qua một máy chủ HTTP thật trên máy này, có đứt mạng và trả lời sai.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;
use zbook_ai::download::{DownloadError, Limits, Phase, download, part_path};
use zbook_ai::model::{ModelProfile, default_model};

/// Máy chủ làm gì ở mỗi lần nối. Hết danh sách thì gửi đúng và đủ.
#[derive(Clone, Copy, Debug)]
enum Act {
    /// Gửi ngần này byte rồi cắt.
    Cut(usize),
    /// Bỏ qua `Range`, gửi lại từ đầu.
    Whole,
    Status(&'static str),
    /// Gửi ngần này byte rồi im lặng.
    Hang(usize),
    /// Đủ độ dài, sai nội dung.
    Wrong,
    /// Trả phần không phải phần được hỏi.
    Shifted,
}

struct Site {
    url: String,
    /// `Range` của từng lần nối.
    asked: Arc<Mutex<Vec<Option<String>>>>,
}

fn answer(mut to: TcpStream, body: &[u8], act: Option<Act>) -> Option<String> {
    let mut range = None;
    for line in BufReader::new(to.try_clone().unwrap()).lines() {
        let line = line.unwrap();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(": ")
            && name.eq_ignore_ascii_case("range")
        {
            range = Some(value.to_owned());
        }
    }
    let from: usize = (range.as_ref())
        .and_then(|r| r.strip_prefix("bytes=")?.strip_suffix('-')?.parse().ok())
        .unwrap_or(0);
    let total = body.len();
    let (from, code) = match act {
        Some(Act::Status(code)) => {
            let page = "<html>";
            let size = page.len();
            write!(
                to,
                "HTTP/1.1 {code}\r\nContent-Length: {size}\r\n\r\n{page}"
            )
            .unwrap();
            return range;
        }
        Some(Act::Whole) => (0, "200 OK"),
        Some(Act::Shifted) => (from + 1, "206 Partial Content"),
        _ if from > 0 => (from, "206 Partial Content"),
        _ => (0, "200 OK"),
    };
    let mut part = body[from..].to_vec();
    if matches!(act, Some(Act::Wrong)) {
        part.fill(b'x');
    }
    write!(
        to,
        "HTTP/1.1 {code}\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{total}\r\n\r\n",
        part.len(),
        total - 1
    )
    .unwrap();
    let send = match act {
        Some(Act::Cut(n) | Act::Hang(n)) => &part[..n],
        _ => &part[..],
    };
    let _ = to.write_all(send);
    if matches!(act, Some(Act::Hang(_))) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(20));
            drop(to);
        });
    }
    range
}

fn site(body: Vec<u8>, acts: Vec<Act>) -> Site {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
    let asked = Arc::<Mutex<Vec<_>>>::default();
    let seen = asked.clone();
    std::thread::spawn(move || {
        let mut acts = acts.into_iter();
        for to in listener.incoming() {
            let range = answer(to.unwrap(), &body, acts.next());
            seen.lock().unwrap().push(range);
        }
    });
    Site { url, asked }
}

fn body() -> Vec<u8> {
    (0..200_000u32).flat_map(|i| i.to_le_bytes()).collect()
}

fn model(url: &str, body: &[u8]) -> ModelProfile {
    use sha2::{Digest, Sha256};
    let sum = Sha256::digest(body);
    ModelProfile {
        file: "model.gguf".into(),
        url: url.into(),
        size: body.len() as u64,
        sha256: sum.iter().map(|b| format!("{b:02x}")).collect(),
        ..default_model().clone()
    }
}

fn limits() -> Limits {
    Limits {
        retry_first: Duration::from_millis(5),
        retry_most: Duration::from_millis(20),
        tick: Duration::from_millis(1),
        spare: 0,
    }
}

type Told = Vec<(Phase, u64)>;

fn run(
    model: &ModelProfile,
    dir: &Path,
    limits: &Limits,
    mut hear: impl FnMut(&Phase, u64, &mut Option<oneshot::Sender<()>>),
) -> (Result<std::path::PathBuf, DownloadError>, Told) {
    let (stop, stopped) = oneshot::channel();
    let (mut stop, mut told) = (Some(stop), Told::new());
    // Đặt phần mã hóa cho `reqwest`; máy khách thật không nhận `http://`
    zbook_ai::download::client().unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let runtime = (tokio::runtime::Builder::new_current_thread().enable_all())
        .build()
        .unwrap();
    let done = runtime.block_on(async {
        let work = download(&client, model, dir, limits, stopped, |phase, got| {
            hear(&phase, got, &mut stop);
            told.push((phase, got));
        });
        let late = tokio::time::timeout(Duration::from_secs(15), work).await;
        late.expect("không dừng")
    });
    (done, told)
}

fn get(model: &ModelProfile, dir: &Path) -> (Result<std::path::PathBuf, DownloadError>, Told) {
    run(model, dir, &limits(), |_, _, _| {})
}

#[test]
fn a_cut_line_goes_on_from_where_it_was() {
    let body = body();
    let acts = vec![
        Act::Status("503 Service Unavailable"),
        Act::Cut(300_000),
        Act::Cut(0),
        Act::Cut(200_000),
    ];
    let site = site(body.clone(), acts);
    let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
    let (file, told) = get(&model, dir.path());
    let file = file.unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), body);
    assert!(!part_path(dir.path(), &model).exists());
    let asked = site.asked.lock().unwrap().clone();
    let at = |n: u32| Some(format!("bytes={n}-"));
    assert_eq!(asked, [None, None, at(300_000), at(300_000), at(500_000)]);
    let offline = |(p, _): &&(Phase, u64)| matches!(p, Phase::Offline(_));
    assert_eq!(told.iter().filter(offline).count(), 4);
    assert_eq!(told.last(), Some(&(Phase::Checking, model.size)));
}

#[test]
fn a_site_that_cannot_go_on_starts_again() {
    let body = body();
    for act in [
        Act::Whole,
        Act::Shifted,
        Act::Status("416 Range Not Satisfiable"),
    ] {
        let site = site(body.clone(), vec![act]);
        let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
        std::fs::write(part_path(dir.path(), &model), &body[..1000]).unwrap();
        let (file, _) = get(&model, dir.path());
        assert_eq!(std::fs::read(file.unwrap()).unwrap(), body, "{act:?}");
    }
}

#[test]
fn a_wrong_file_is_thrown_away() {
    let body = body();
    let site = site(body.clone(), vec![Act::Wrong]);
    let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
    let (file, _) = get(&model, dir.path());
    assert!(matches!(file, Err(DownloadError::Damaged)), "{file:?}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    // Lần sau tải lại từ đầu
    assert!(get(&model, dir.path()).0.is_ok());
}

#[test]
fn a_longer_file_is_not_ours() {
    let body = body();
    let site = site(body.clone(), vec![]);
    let mut model = model(&site.url, &body);
    model.size -= 10;
    let dir = tempfile::tempdir().unwrap();
    let (file, _) = get(&model, dir.path());
    assert!(matches!(file, Err(DownloadError::Damaged)), "{file:?}");
}

#[test]
fn a_page_that_is_gone_is_said_at_once() {
    let site = site(body(), vec![Act::Status("404 Not Found")]);
    let (model, dir) = (model(&site.url, &body()), tempfile::tempdir().unwrap());
    let (file, _) = get(&model, dir.path());
    assert!(matches!(file, Err(DownloadError::Refused(c)) if c == 404));
}

#[test]
fn stopping_keeps_what_is_there() {
    let body = body();
    let site = site(body.clone(), vec![Act::Hang(300_000)]);
    let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
    let (file, _) = run(&model, dir.path(), &limits(), |_, got, stop| {
        if got == 300_000 {
            stop.take();
        }
    });
    assert!(matches!(file, Err(DownloadError::Stopped)), "{file:?}");
    let part = part_path(dir.path(), &model);
    assert_eq!(std::fs::read(&part).unwrap(), body[..300_000]);
    assert!(get(&model, dir.path()).0.is_ok());
}

#[test]
fn stopping_while_checking_keeps_the_whole_part() {
    let body = body();
    let site = site(body.clone(), vec![]);
    let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
    let (file, _) = run(&model, dir.path(), &limits(), |phase, _, stop| {
        if *phase == Phase::Checking {
            stop.take();
        }
    });
    assert!(matches!(file, Err(DownloadError::Stopped)), "{file:?}");
    // Đủ rồi thì không nối mạng nữa
    assert!(get(&model, dir.path()).0.is_ok());
    assert_eq!(site.asked.lock().unwrap().len(), 1);
}

#[test]
fn no_room_is_said_before_loading() {
    let body = body();
    let site = site(body.clone(), vec![]);
    let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
    let spare = u64::MAX / 2;
    let limits = Limits { spare, ..limits() };
    let (file, _) = run(&model, dir.path(), &limits, |_, _, _| {});
    let need = model.size + spare;
    assert!(
        matches!(file, Err(DownloadError::NoSpace { need: n, free }) if n == need && free > 0),
        "{file:?}"
    );
    assert!(site.asked.lock().unwrap().is_empty());
}

#[test]
fn a_page_in_place_of_the_file_keeps_what_was_loaded() {
    let body = body();
    let site = site(body.clone(), vec![Act::Status("200 OK")]);
    let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
    std::fs::write(part_path(dir.path(), &model), &body[..799_000]).unwrap();
    let (file, _) = get(&model, dir.path());
    assert_eq!(std::fs::read(file.unwrap()).unwrap(), body);
    let from = Some("bytes=799000-".to_owned());
    assert_eq!(*site.asked.lock().unwrap(), [from.clone(), from]);
}

#[test]
fn a_part_longer_than_the_file_starts_over() {
    let body = body();
    let site = site(body.clone(), vec![]);
    let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
    std::fs::write(part_path(dir.path(), &model), vec![0; body.len() + 5]).unwrap();
    let (file, told) = get(&model, dir.path());
    assert_eq!(std::fs::read(file.unwrap()).unwrap(), body);
    assert_eq!(*site.asked.lock().unwrap(), [None]);
    assert!(!told.iter().any(|(p, _)| matches!(p, Phase::Offline(_))));
}

/// Ổ ngoài rút ra rồi cắm lại: file vẫn ở đó thì chỉ cần kiểm.
#[test]
fn a_good_file_already_there_is_used() {
    let body = body();
    let site = site(body.clone(), vec![]);
    let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
    let here = dir.path().join("model.gguf");
    std::fs::write(&here, &body).unwrap();
    assert_eq!(get(&model, dir.path()).0.unwrap(), here);
    assert!(site.asked.lock().unwrap().is_empty());
}

#[test]
fn another_file_of_the_same_name_is_left_alone() {
    let body = body();
    let site = site(body.clone(), vec![]);
    let (model, dir) = (model(&site.url, &body), tempfile::tempdir().unwrap());
    // Một file khác cỡ, một file đúng cỡ mà khác chữ
    let theirs = [b"theirs".to_vec(), vec![1; body.len()]];
    for (i, theirs) in theirs.iter().enumerate() {
        let here = dir.path().join("model.gguf");
        std::fs::write(&here, theirs).unwrap();
        let file = get(&model, dir.path()).0.unwrap();
        assert_eq!(file, dir.path().join(format!("model ({}).gguf", i + 2)));
        assert_eq!(&std::fs::read(here).unwrap(), theirs);
    }
}
