//! Khởi động tiến trình con. Trên Windows: không hiện cửa sổ đen, ưu tiên thấp, và chết theo app.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// Cách chạy worker. App dùng [`WorkerCommand::this_exe`]; test thay bằng chương trình của nó.
#[derive(Clone, Debug)]
pub struct WorkerCommand {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub envs: Vec<(OsString, OsString)>,
    /// Nơi ghi stderr của worker. `None`: dùng chung với app.
    pub log: Option<PathBuf>,
}

impl WorkerCommand {
    /// Chính file exe này với `--worker`.
    pub fn this_exe() -> io::Result<Self> {
        Ok(Self {
            program: std::env::current_exe()?,
            args: vec!["--worker".into()],
            envs: Vec::new(),
            log: None,
        })
    }

    pub(crate) fn spawn(&self) -> io::Result<Child> {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args)
            .envs(self.envs.iter().map(|(k, v)| (k, v)));
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped());
        if let Some(path) = &self.log {
            cmd.stderr(
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)?,
            );
        }
        quiet(&mut cmd);
        let mut child = cmd.spawn()?;
        if let Err(e) = tie_to_app(&child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Ok(child)
    }
}

/// Không mở cửa sổ console và chạy ở `BELOW_NORMAL`. Hệ điều hành khác: không làm gì.
pub(crate) fn quiet(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
        cmd.creation_flags((CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS).0);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

#[cfg(not(windows))]
fn tie_to_app(_child: &Child) -> io::Result<()> {
    Ok(())
}

/// Đưa worker vào Job Object của app. Tesseract do worker chạy tự thuộc cùng job, nên app sập thì không còn tiến trình
/// nào sót lại.
#[cfg(windows)]
fn tie_to_app(child: &Child) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::AssignProcessToJobObject;

    // SAFETY: cả hai handle còn sống: job giữ tới hết tiến trình, handle của `child` do `Child` giữ.
    unsafe { AssignProcessToJobObject(job()?, HANDLE(child.as_raw_handle())) }?;
    Ok(())
}

/// Job dùng chung cho mọi worker. Không bao giờ đóng: Windows đóng handle khi app kết thúc, và đó chính là lúc các tiến
/// trình trong job bị tắt.
#[cfg(windows)]
fn job() -> io::Result<windows::Win32::Foundation::HANDLE> {
    use std::sync::{Mutex, PoisonError};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows::core::PCWSTR;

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
