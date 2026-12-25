//! `llama-server` giả cho `tests/server.rs`. "File model" là kịch bản JSON; mỗi việc xảy ra được
//! ghi một dòng vào `<file model>.log`. Chỉ biên dịch với feature `fake-server`.

use std::{
    fs::OpenOptions,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::exit,
    sync::Arc,
    thread,
    time::Duration,
};

use serde_json::{Value, json};

struct Fake {
    script: Value,
    log: String,
    /// Kịch bản của lần chạy này: `die[n]`, `speed[n]` theo thứ tự khởi động.
    launch: usize,
    key: String,
}

impl Fake {
    fn note(&self, line: &str) {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
            .unwrap();
        f.write_all(format!("{line}\n").as_bytes()).unwrap();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--list-devices") {
        println!("Available devices:");
        println!("  Vulkan0: AMD Radeon Graphics (RADV RENOIR) (16384 MiB, 15000 MiB free)");
        println!("  Vulkan1: NVIDIA GeForce GTX 1650 (4096 MiB, 3900 MiB free)");
        return;
    }
    let arg = |name: &str| args[args.iter().position(|a| a == name).unwrap() + 1].clone();
    let model = arg("-m");
    let log = format!("{model}.log");
    let launch = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("start"))
        .count();
    let key = std::env::var("LLAMA_API_KEY").unwrap();
    assert!(
        !args.iter().any(|a| a.contains(&key)),
        "khóa lọt lên dòng lệnh"
    );
    let script = serde_json::from_str(&std::fs::read_to_string(&model).unwrap()).unwrap();
    let fake = Arc::new(Fake {
        script,
        log,
        launch,
        key,
    });
    // Mở cổng trước khi ghi `start`: mất cổng thì app thử cổng khác, không tính là một lần chạy.
    let listener = TcpListener::bind(("127.0.0.1", arg("--port").parse().unwrap())).unwrap();
    fake.note(&format!(
        "start pid={} device={} ngl={} ctx={}",
        std::process::id(),
        arg("--device"),
        arg("-ngl"),
        arg("-c")
    ));

    let ngl: u64 = arg("-ngl").parse().unwrap();
    if fake.script["fail_ngl"]
        .as_array()
        .is_some_and(|a| a.contains(&json!(ngl)))
    {
        exit(1);
    }
    let mut health = 0;
    for tcp in listener.incoming() {
        let mut tcp = tcp.unwrap();
        let (path, auth, body) = read_request(&tcp);
        if path == "/health" {
            // Lần hỏi đầu trả 503 như khi đang nạp model.
            health += 1;
            reply(
                &mut tcp,
                if health > 1 {
                    "200 OK"
                } else {
                    "503 Service Unavailable"
                },
                "{}",
            );
        } else if auth != format!("Bearer {}", fake.key) {
            reply(
                &mut tcp,
                "401 Unauthorized",
                r#"{"error":{"message":"sai khóa"}}"#,
            );
        } else if path == "/v1/models" {
            reply(&mut tcp, "200 OK", "{}");
        } else {
            let fake = fake.clone();
            thread::spawn(move || chat(&fake, tcp, &serde_json::from_slice(&body).unwrap()));
        }
    }
}

fn read_request(tcp: &TcpStream) -> (String, String, Vec<u8>) {
    let mut reader = BufReader::new(tcp);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
    let (mut auth, mut length) = (String::new(), 0);
    loop {
        line.clear();
        reader.read_line(&mut line).unwrap();
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        match name.to_ascii_lowercase().as_str() {
            "authorization" => auth = value.to_owned(),
            "content-length" => length = value.parse().unwrap(),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    (path, auth, body)
}

fn reply(tcp: &mut TcpStream, status: &str, body: &str) {
    let _ = write!(
        tcp,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

fn chat(fake: &Fake, mut tcp: TcpStream, req: &Value) {
    assert_eq!(req["stream"], true);
    if req["messages"][1]["content"] == "quá dài" {
        return reply(
            &mut tcp,
            "400 Bad Request",
            r#"{"error":{"message":"vượt context","code":400}}"#,
        );
    }
    let die = fake.script["die"][fake.launch].as_str().unwrap_or("no");
    fake.note("chat");
    if die == "before" {
        exit(1);
    }
    write!(
        tcp,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n"
    )
    .unwrap();
    let reading = json!({"choices": [{"index": 0, "finish_reason": null, "delta": {"content": null}}],
        "prompt_progress": {"total": 900, "cache": 0, "processed": 512, "time_ms": 1}});
    for _ in 0..fake.script["reading"].as_u64().unwrap_or(0) {
        thread::sleep(Duration::from_millis(400));
        let _ = send_event(&mut tcp, &reading.to_string());
    }
    let endless = req["messages"][1]["content"] == "mãi mãi";
    let mut words = ["{\"câu\":", "\"Vì sao ", "đạo hàm ", "bằng không?\"}"]
        .iter()
        .cycle();
    for n in 0.. {
        if !endless && n == 4 {
            break;
        }
        if die == "middle" && n == 2 {
            exit(1);
        }
        let event = json!({"choices": [{"index": 0, "finish_reason": null, "delta": {"content": words.next()}}]});
        if send_event(&mut tcp, &event.to_string()).is_err() {
            return fake.note("disconnect");
        }
        if endless {
            thread::sleep(Duration::from_millis(10));
        }
    }
    let speed = fake.script["speed"][fake.launch].as_f64().unwrap_or(40.0);
    let last = json!({
        "choices": [{"index": 0, "finish_reason": "stop", "delta": {}}],
        "timings": {"cache_n": 0, "prompt_n": 5, "prompt_per_second": 100.0, "predicted_n": 20, "predicted_per_second": speed},
    });
    let _ = send_event(&mut tcp, &last.to_string());
    let _ = send_event(&mut tcp, "[DONE]");
    let _ = tcp.write_all(b"0\r\n\r\n");
}

/// Cắt mỗi 5 byte, nên ký tự tiếng Việt luôn bị cắt giữa chừng.
fn send_event(tcp: &mut TcpStream, data: &str) -> std::io::Result<()> {
    for part in format!("data: {data}\n\n").as_bytes().chunks(5) {
        write!(tcp, "{:x}\r\n", part.len())?;
        tcp.write_all(part)?;
        tcp.write_all(b"\r\n")?;
        tcp.flush()?;
    }
    Ok(())
}
