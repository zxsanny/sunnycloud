//! Opens the third-party notices that the build puts beside the program (owner decision D36,
//! `scripts/ci/desktop-build-settings.sh`) with what the system opens a text file with.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const FILE: &str = "third-party-licences.txt";

#[cfg(all(unix, not(target_os = "macos")))]
const OPENER: &str = "xdg-open";
#[cfg(target_os = "macos")]
const OPENER: &str = "open";
// Not `explorer.exe`, which reports failure when it worked, and not `cmd /C start`, which reads the path as a command.
#[cfg(windows)]
const OPENER: &str = "notepad.exe";

/// Beside the program; in a macOS bundle the program is in `Contents/MacOS` and the notices in `Contents/Resources`.
fn notices(program: &Path) -> PathBuf {
    let beside = program.with_file_name(FILE);
    let in_bundle = program
        .parent()
        .filter(|folder| folder.ends_with("Contents/MacOS"))
        .map(|folder| folder.with_file_name("Resources").join(FILE));
    match in_bundle {
        Some(file) if !beside.is_file() => file,
        _ => beside,
    }
}

/// The command that shows the notices of `program`; an error when the file is not there.
fn command(program: &Path) -> io::Result<Command> {
    let file = notices(program);
    if !file.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} is not there", file.display()),
        ));
    }
    let mut command = Command::new(OPENER);
    command
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}

/// `xdg-open` returns once it has handed the file on, so its status is the answer; Notepad runs until it is closed.
pub(super) fn open() -> io::Result<()> {
    let mut command = command(&std::env::current_exe()?)?;
    #[cfg(windows)]
    {
        command.spawn()?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let status = command.status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("{OPENER} ended with {status}")))
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn the_opener_gets_the_file_beside_the_program() {
        // Arrange
        let folder = tempfile::tempdir().expect("folder");
        std::fs::write(folder.path().join(FILE), "licences").expect("file");

        // Act
        let command = command(&folder.path().join("sunnycloud-settings")).expect("command");

        // Assert
        assert_eq!(command.get_program(), OPENER);
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [folder.path().join(FILE).as_os_str()]
        );
    }

    #[test]
    fn the_notices_of_a_mac_bundle_are_in_its_resources() {
        // Arrange
        let folder = tempfile::tempdir().expect("folder");
        let resources = folder.path().join("SunnyCloud.app/Contents/Resources");
        std::fs::create_dir_all(&resources).expect("folders");
        std::fs::write(resources.join(FILE), "licences").expect("file");
        let program = folder
            .path()
            .join("SunnyCloud.app/Contents/MacOS/sunnycloud-settings");

        // Act
        let command = command(&program).expect("command");

        // Assert
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [resources.join(FILE).as_os_str()]
        );
    }

    #[test]
    fn a_missing_file_is_an_error_and_nothing_is_run() {
        // Arrange
        let folder = tempfile::tempdir().expect("folder");

        // Act
        let refused = command(&folder.path().join("sunnycloud-settings"));

        // Assert
        assert_eq!(
            refused.map(|_| ()).map_err(|error| error.kind()),
            Err(io::ErrorKind::NotFound)
        );
    }
}
