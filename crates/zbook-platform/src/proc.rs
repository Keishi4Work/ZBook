//! Tạo tiến trình con: chết theo app, không hiện cửa sổ console, ưu tiên theo loại việc (07 mục 2).

use std::io;
use std::process::{Child, Command, ExitStatus};
use std::sync::OnceLock;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Normal,
    /// Việc nền: nhường CPU và ổ đĩa cho app.
    Background,
    /// Chỉ chạy khi máy rảnh. Dùng cho OCR, chiếm trọn một nhân trong nhiều giây.
    Idle,
}

/// Tiến trình con tự sập (đọc nhầm bộ nhớ, `abort`…), khác với bị hệ điều hành hay app tắt.
pub fn crashed(status: ExitStatus) -> bool {
    sys::crashed(status)
}

/// Thời gian CPU mà tiến trình con đã dùng. `None` khi hệ không cho biết.
pub fn cpu_time(child: &Child) -> Option<Duration> {
    sys::cpu_time(child)
}

struct Request {
    cmd: Command,
    priority: Priority,
    done: flume::Sender<io::Result<Child>>,
}

/// Chạy `cmd`; tiến trình con bị tắt khi tiến trình này kết thúc, kể cả khi sập.
///
/// Trên Linux, `PR_SET_PDEATHSIG` bắn khi **luồng** đã tạo tiến trình con kết thúc, nên mọi tiến trình con được tạo
/// từ một luồng sống suốt đời app.
pub fn spawn(cmd: Command, priority: Priority) -> io::Result<Child> {
    static THREAD: OnceLock<flume::Sender<Request>> = OnceLock::new();
    let requests = match THREAD.get() {
        Some(tx) => tx,
        None => {
            let (tx, rx) = flume::unbounded::<Request>();
            std::thread::Builder::new()
                .name("proc-spawn".into())
                .spawn(move || {
                    for r in rx {
                        let _ = r.done.send(sys::spawn(r.cmd, r.priority));
                    }
                })?;
            // Hai nơi cùng gọi lần đầu: luồng thừa tự thoát vì kênh của nó đóng.
            THREAD.get_or_init(|| tx)
        }
    };
    let (done, result) = flume::bounded(1);
    let request = Request {
        cmd,
        priority,
        done,
    };
    let gone = || io::Error::other("luồng proc-spawn đã dừng");
    requests.send(request).map_err(|_| gone())?;
    result.recv().unwrap_or_else(|_| Err(gone()))
}

#[cfg(target_os = "linux")]
mod sys {
    use super::Priority;
    use std::io;
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::{Child, Command, ExitStatus};
    use std::time::Duration;

    pub fn cpu_time(child: &Child) -> Option<Duration> {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", child.id())).ok()?;
        // Tên chương trình có thể chứa dấu cách nên đếm từ dấu `)` cuối; `utime`, `stime` là trường 14 và 15
        let mut fields = stat.rsplit(')').next()?.split_whitespace().skip(11);
        let mut ticks = || fields.next()?.parse::<u64>().ok();
        let used = ticks()? + ticks()?;
        // SAFETY: chỉ đọc một hằng số của hệ.
        let per_second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        Some(Duration::from_secs(used) / u32::try_from(per_second).ok().filter(|n| *n > 0)?)
    }

    pub fn crashed(status: ExitStatus) -> bool {
        let signals = [
            libc::SIGSEGV,
            libc::SIGABRT,
            libc::SIGBUS,
            libc::SIGILL,
            libc::SIGFPE,
            libc::SIGTRAP,
        ];
        status.signal().is_some_and(|s| signals.contains(&s))
    }

    const NICE: libc::c_int = 10;
    /// `linux/ioprio.h`: `IOPRIO_WHO_PROCESS`, và lớp idle đã dịch vào 3 bit cao.
    const IOPRIO_WHO_PROCESS: libc::c_int = 1;
    const IOPRIO_IDLE: libc::c_int = 3 << 13;

    pub fn spawn(mut cmd: Command, priority: Priority) -> io::Result<Child> {
        let app = std::process::id();
        // SAFETY: giữa `fork` và `exec` chỉ gọi thẳng lời gọi hệ thống, không cấp phát và không khóa.
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(io::Error::last_os_error());
                }
                // App chết ngay trước `prctl` thì tín hiệu sẽ không bao giờ tới.
                if libc::getppid() as u32 != app {
                    return Err(io::Error::from_raw_os_error(libc::ESRCH));
                }
                // App chặn tín hiệu thoát để tự đóng êm (`quit`); tiến trình con không được thừa hưởng việc đó.
                let mut none = std::mem::zeroed::<libc::sigset_t>();
                libc::sigemptyset(&mut none);
                libc::pthread_sigmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
                if priority != Priority::Normal {
                    // Không hạ được ưu tiên thì vẫn chạy.
                    libc::setpriority(libc::PRIO_PROCESS, 0, NICE);
                    libc::syscall(
                        libc::SYS_ioprio_set,
                        IOPRIO_WHO_PROCESS,
                        0 as libc::c_int,
                        IOPRIO_IDLE,
                    );
                }
                if priority == Priority::Idle {
                    let zero: libc::sched_param = std::mem::zeroed();
                    libc::sched_setscheduler(0, libc::SCHED_IDLE, &raw const zero);
                }
                Ok(())
            });
        }
        cmd.spawn()
    }
}

#[cfg(windows)]
mod sys {
    use super::Priority;
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, ExitStatus};
    use std::sync::{Mutex, PoisonError};
    use std::time::Duration;
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows::Win32::System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, GetProcessTimes,
    };
    use windows::core::PCWSTR;

    pub fn cpu_time(child: &Child) -> Option<Duration> {
        let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: handle do `child` giữ, bốn con trỏ sống qua lời gọi.
        unsafe {
            GetProcessTimes(
                HANDLE(child.as_raw_handle()),
                &raw mut created,
                &raw mut exited,
                &raw mut kernel,
                &raw mut user,
            )
            .ok()?;
        }
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        // Đơn vị 100 ns
        Some(Duration::from_nanos(
            (ticks(kernel) + ticks(user)).saturating_mul(100),
        ))
    }

    /// Mã lỗi NTSTATUS bắt đầu từ `0xC0000000`; `abort` của Rust cho `0xC0000409`. Kiểm tra nội bộ của PDFium dùng
    /// `int3`, ra `0x80000003`.
    pub fn crashed(status: ExitStatus) -> bool {
        status
            .code()
            .is_some_and(|c| c as u32 >= 0xC000_0000 || c as u32 == 0x8000_0003)
    }

    pub fn spawn(mut cmd: Command, priority: Priority) -> io::Result<Child> {
        let class = match priority {
            Priority::Normal => CREATE_NO_WINDOW,
            Priority::Background | Priority::Idle => CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS,
        };
        cmd.creation_flags(class.0);
        let mut child = cmd.spawn()?;
        // SAFETY: cả hai handle còn sống: job giữ tới hết tiến trình, handle của `child` do `Child` giữ.
        let tied = job().and_then(|job| unsafe {
            AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())).map_err(Into::into)
        });
        if let Err(e) = tied {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Ok(child)
    }

    /// Job dùng chung cho mọi tiến trình con. Không bao giờ đóng: Windows đóng handle khi app kết thúc, và đó chính
    /// là lúc các tiến trình trong job bị tắt.
    fn job() -> io::Result<HANDLE> {
        static JOB: Mutex<Option<usize>> = Mutex::new(None);
        let mut slot = JOB.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(raw) = *slot {
            return Ok(HANDLE(raw as *mut _));
        }
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` sống qua lời gọi và kích thước truyền vào đúng là của nó.
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null())?;
            if let Err(e) = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of_val(&info) as u32,
            ) {
                let _ = CloseHandle(job);
                return Err(e.into());
            }
            *slot = Some(job.0 as usize);
            Ok(job)
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod sys {
    use super::Priority;
    use std::io;
    use std::process::{Child, Command, ExitStatus};
    use std::time::Duration;

    pub fn cpu_time(_: &Child) -> Option<Duration> {
        None
    }

    pub fn crashed(status: ExitStatus) -> bool {
        status.code().is_none()
    }

    pub fn spawn(mut cmd: Command, _: Priority) -> io::Result<Child> {
        cmd.spawn()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::time::Instant;

    fn alive(pid: u32) -> bool {
        // Tiến trình đã chết mà chưa ai nhận xác vẫn còn trong /proc với trạng thái Z.
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|s| !s.rsplit(')').next().unwrap_or("").starts_with(" Z"))
    }

    fn sleeper() -> Command {
        let mut cmd = Command::new("sleep");
        cmd.arg("60");
        cmd
    }

    /// Luồng gọi kết thúc thì tiến trình con vẫn sống.
    #[test]
    fn children_outlive_the_calling_thread() {
        let caller = std::thread::spawn(|| spawn(sleeper(), Priority::Idle).unwrap());
        let mut child = caller.join().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(alive(child.id()));
        let policy = std::fs::read_to_string(format!("/proc/{}/sched", child.id()));
        if let Ok(p) = policy {
            assert!(
                p.lines()
                    .any(|l| l.starts_with("policy") && l.ends_with('5')),
                "SCHED_IDLE"
            );
        }
        child.kill().unwrap();
        child.wait().unwrap();
    }

    /// App bị giết: test này tự chạy lại chính nó làm "app", rồi giết "app" đó.
    #[test]
    fn children_die_with_the_app() {
        const AS_APP: &str = "ZBOOK_TEST_AS_APP";
        if std::env::var_os(AS_APP).is_some() {
            let mut child = spawn(sleeper(), Priority::Background).unwrap();
            println!("\npid {}", child.id());
            child.wait().unwrap();
            return;
        }
        let mut app = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "proc::tests::children_die_with_the_app"])
            .arg("--nocapture")
            .env(AS_APP, "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = BufReader::new(app.stdout.take().unwrap())
            .lines()
            .find_map(|l| l.unwrap().strip_prefix("pid ").map(str::to_owned))
            .unwrap();
        let pid: u32 = pid.parse().unwrap();
        assert!(alive(pid));
        app.kill().unwrap();
        app.wait().unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while alive(pid) {
            assert!(Instant::now() < end, "tiến trình con còn sống");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn cpu_time_counts_work_not_waiting() {
        let mut waiting = spawn(sleeper(), Priority::Normal).unwrap();
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "while :; do :; done"]);
        let mut busy = spawn(cmd, Priority::Normal).unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        while cpu_time(&busy).unwrap() < Duration::from_millis(200) {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(cpu_time(&waiting).unwrap() < Duration::from_millis(100));
        for child in [&mut waiting, &mut busy] {
            child.kill().unwrap();
            child.wait().unwrap();
        }
    }

    #[test]
    fn only_a_crash_counts_as_a_crash() {
        let run = |script: &str| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            spawn(cmd, Priority::Normal).unwrap().wait().unwrap()
        };
        assert!(crashed(run("kill -SEGV $$")));
        assert!(!crashed(run("kill -KILL $$")));
        assert!(!crashed(run("exit 3")));
    }

    #[test]
    fn a_missing_program_is_an_error() {
        assert!(spawn(Command::new("/khong/co"), Priority::Normal).is_err());
    }
}
