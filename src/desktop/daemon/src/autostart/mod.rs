//! Starts the daemon when the user signs in: a systemd user unit on Linux, a logon task on Windows, a launch agent
//! on macOS (14 §5).

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub(crate) use macos::open_application;
/// The argument the launch agent of macOS starts the program with.
#[cfg(target_os = "macos")]
pub(crate) const AT_SIGN_IN: &str = "--at-sign-in";
#[cfg(any(windows, test))]
mod task;
#[cfg(windows)]
mod windows;

use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum AutostartError {
    /// The path cannot be written into a unit or a task.
    #[error("the path of the program cannot be used for a start at sign-in")]
    Program,
    #[error("the start at sign-in cannot be changed: {0}")]
    Io(#[from] io::Error),
    /// What the system's service manager or task scheduler said.
    #[error("the system refused to change the start at sign-in: {0}")]
    Refused(String),
}

/// The autostart setting, as the system has it. The calls wait for other processes.
pub trait Autostart: Send + Sync {
    fn is_on(&self) -> Result<bool, AutostartError>;

    /// Neither starts nor stops the daemon now.
    fn set(&self, on: bool) -> Result<(), AutostartError>;
}

pub struct SystemAutostart {
    #[cfg_attr(
        target_os = "macos",
        expect(dead_code, reason = "the launch agent of the bundle names the program")
    )]
    program: PathBuf,
}

impl SystemAutostart {
    /// `program` is the daemon.
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }
}
