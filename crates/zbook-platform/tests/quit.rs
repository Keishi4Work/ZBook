//! Chạy riêng một tiến trình: mặt nạ tín hiệu phải đặt trước mọi luồng, mà khung test thường đã có sẵn nhiều luồng.

#[cfg(target_os = "linux")]
fn main() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    const CHILD: &str = "ZBOOK_TEST_QUIT_CHILD";
    if std::env::var_os(CHILD).is_some() {
        zbook_platform::quit::on_request(|| std::process::exit(7)).unwrap();
        std::thread::spawn(|| std::thread::sleep(Duration::from_secs(20)));
        println!("sẵn sàng");
        std::thread::sleep(Duration::from_secs(20));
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
    let kill = Command::new("kill").arg(child.id().to_string()).status();
    assert!(kill.unwrap().success());
    assert_eq!(
        child.wait().unwrap().code(),
        Some(7),
        "phải chạy phần thoát êm chứ không chết vì tín hiệu"
    );
    println!("test quit ... ok");
}

#[cfg(not(target_os = "linux"))]
fn main() {}
