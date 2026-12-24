//! Khởi động worker.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use zbook_platform::proc::{self, Priority};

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
        proc::spawn(cmd, Priority::Background)
    }
}
