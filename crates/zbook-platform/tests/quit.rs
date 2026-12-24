//! Chạy riêng một tiến trình: mặt nạ tín hiệu phải đặt trước mọi luồng, mà khung test thường đã có sẵn nhiều luồng.

#[cfg(target_os = "linux")]
fn main() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    const CHILD: &str = "ZBOOK_TEST_QUIT_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let (ask, asked) = std::sync::mpsc::channel();
        zbook_platform::quit::on_request(move || ask.send(()).unwrap()).unwrap();
        std::thread::spawn(|| std::thread::sleep(Duration::from_secs(20)));
        let mut sleep = Command::new("sleep");
        sleep.arg("20");
        let mut worker =
            zbook_platform::proc::spawn(sleep, zbook_platform::proc::Priority::Normal).unwrap();
        let status = std::fs::read_to_string(format!("/proc/{}/status", worker.id())).unwrap();
        let blocked = status.lines().find(|l| l.starts_with("SigBlk")).unwrap();
        assert!(
            blocked.ends_with("\t0000000000000000"),
            "tiến trình con vẫn phải nhận tín hiệu: {blocked}"
        );
        worker.kill().unwrap();
        worker.wait().unwrap();
        println!("sẵn sàng");
        if asked.recv_timeout(Duration::from_secs(20)).is_ok() {
            // Lúc lưu dở thì tín hiệu tới sau không được giết app
            std::thread::sleep(Duration::from_millis(300));
            std::process::exit(7);
        }
        return;
    }
    let mut child = Command::new(std::env::current_exe().unwrap())
        .env(CHILD, "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    for signal in ["-TERM", "-HUP", "-INT"] {
        let id = child.id().to_string();
        let kill = Command::new("kill").args([signal, &id]).status();
        assert!(kill.unwrap().success());
    }
    assert_eq!(
        child.wait().unwrap().code(),
        Some(7),
        "phải chạy phần thoát êm chứ không chết vì tín hiệu"
    );
    println!("test quit ... ok");
}

#[cfg(not(target_os = "linux"))]
fn main() {}
