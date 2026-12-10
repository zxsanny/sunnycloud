//! Starts other programs for the user: the browser, the settings window, the file manager.

use std::ffi::OsStr;
use std::io;
use std::process::{Command, Stdio};

/// Opens a web address or a folder with the user's default program. Returns at once; a failure is logged.
pub fn open(target: &str) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    return start("xdg-open", &[target]);
    #[cfg(windows)]
    return start("explorer.exe", &[target]);
    #[cfg(target_os = "macos")]
    return start("open", &[target]);
}

/// Starts a program with a window. Returns at once; a failure is logged.
pub fn start(program: impl AsRef<OsStr>, args: &[&str]) -> io::Result<()> {
    let direct = {
        let mut command = Command::new(program.as_ref());
        command.args(args);
        command
    };
    #[cfg(target_os = "linux")]
    let commands = vec![by_the_session(program.as_ref(), args), direct];
    #[cfg(not(target_os = "linux"))]
    let commands = vec![direct];
    // On its own thread: some programs stay until their window closes.
    std::thread::Builder::new()
        .name("launch".to_owned())
        .spawn(move || run_first(commands))?;
    Ok(())
}

/// A daemon that starts at sign-in is there before the desktop, so it does not know the display. The service
/// manager of the user does, once the desktop is up. And a program it starts stays when the daemon ends.
#[cfg(target_os = "linux")]
fn by_the_session(program: &OsStr, args: &[&str]) -> Command {
    let mut command = Command::new("systemd-run");
    command.args(["--user", "--collect", "--quiet"]);
    // What the program leaves running in the background goes on.
    command.args(["--property=Type=exec", "--property=KillMode=process"]);
    // Without a description the journal shows the arguments, and a sign-in address has a code in it.
    command.args(["--description=opened by sunnycloud", "--"]);
    command.arg(program);
    // The manager puts variables in place of `$NAME`.
    command.args(args.iter().map(|arg| arg.replace('$', "$$")));
    command
}

/// Runs the first of `commands` that works.
fn run_first(commands: Vec<Command>) {
    let tries = commands.len();
    for (number, mut command) in commands.into_iter().enumerate() {
        let status = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match status {
            // Explorer answers 1 also when it opened the window.
            Ok(status) if status.success() || cfg!(windows) => return,
            Ok(status) if number + 1 == tries => {
                tracing::warn!(?status, "a program started by the daemon failed");
            }
            Err(error) if number + 1 == tries => {
                tracing::warn!(%error, "a program cannot be started");
            }
            Ok(_) | Err(_) => tracing::debug!("no service manager to start a program"),
        }
    }
}
