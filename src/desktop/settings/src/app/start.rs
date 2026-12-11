//! Starts the daemon the way the system does at sign-in. The window itself never starts the program, so there can be
//! no second daemon with another environment (15 §7).

use std::io;
use std::process::{Command, Stdio};

/// The names the daemon gives its unit and its task (14, `autostart`).
#[cfg(not(windows))]
fn command() -> io::Result<Command> {
    let mut command = Command::new("systemctl");
    command.args(["--user", "start", "sunnycloud.service"]);
    Ok(command)
}

#[cfg(windows)]
fn command() -> io::Result<Command> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let sid = crate::daemon_client::current_user_sid()?;
    let mut command = Command::new("schtasks.exe");
    command
        .args(["/Run", "/TN", &format!("sunnycloud {sid}")])
        .creation_flags(CREATE_NO_WINDOW);
    Ok(command)
}

/// Waits for the command, not for the daemon.
pub(super) fn daemon() -> io::Result<()> {
    let status = command()?
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the start command ended with {status}"
        )))
    }
}
