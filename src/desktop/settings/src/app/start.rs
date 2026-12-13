//! Starts the daemon the way the system does at sign-in. The window itself never starts the program, so there can be
//! no second daemon with another environment (15 §7).

use std::io;
#[cfg(any(target_os = "macos", test))]
use std::path::Path;
use std::process::{Command, Stdio};

/// macOS has no service to ask: the application is opened, as its login agent does (14 §5).
#[cfg(target_os = "macos")]
fn command() -> io::Result<Command> {
    open_bundle(&std::env::current_exe()?)
}

/// `program` is `SunnyCloud.app/Contents/MacOS/sunnycloud-settings`; an error outside a bundle. `-n`, because this
/// window already runs from the bundle and the system would otherwise only bring it to the front.
#[cfg(any(target_os = "macos", test))]
fn open_bundle(program: &Path) -> io::Result<Command> {
    let bundle = program
        .ancestors()
        .nth(3)
        .filter(|path| path.extension().is_some_and(|extension| extension == "app"))
        .ok_or_else(|| io::Error::other("the window is not in an application bundle"))?;
    let mut command = Command::new("/usr/bin/open");
    command.args(["-g", "-n"]).arg(bundle);
    Ok(command)
}

/// The names the daemon gives its unit and its task (14, `autostart`).
#[cfg(all(unix, not(target_os = "macos")))]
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

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn on_a_mac_the_start_button_opens_the_bundle_of_the_window() {
        // Arrange
        let program = Path::new("/Applications/SunnyCloud.app/Contents/MacOS/sunnycloud-settings");

        // Act
        let command = open_bundle(program).expect("command");
        let outside = open_bundle(Path::new("/usr/local/bin/sunnycloud-settings"));

        // Assert
        assert_eq!(command.get_program(), "/usr/bin/open");
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            ["-g", "-n", "/Applications/SunnyCloud.app"]
        );
        assert!(outside.is_err());
    }
}
