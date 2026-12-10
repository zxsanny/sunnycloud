use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::{env, fs, io};

use super::{Autostart, AutostartError, SystemAutostart};

const UNIT: &str = "sunnycloud.service";

impl Autostart for SystemAutostart {
    fn is_on(&self) -> Result<bool, AutostartError> {
        Ok(systemctl(&["is-enabled", UNIT])?.status.success())
    }

    fn set(&self, on: bool) -> Result<(), AutostartError> {
        let path = units()?.join(UNIT);
        if on {
            let text = unit_text(&self.program)?;
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(&path, text)?;
            return done(systemctl(&["enable", UNIT])?);
        }
        if !path.try_exists()? {
            return Ok(());
        }
        done(systemctl(&["disable", UNIT])?)?;
        fs::remove_file(&path)?;
        done(systemctl(&["daemon-reload"])?)
    }
}

/// The user's own units.
fn units() -> Result<PathBuf, AutostartError> {
    let config = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let config = config
        .filter(|path| path.is_absolute())
        .or_else(|| Some(env::home_dir()?.join(".config")))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?;
    Ok(config.join("systemd/user"))
}

fn systemctl(args: &[&str]) -> io::Result<Output> {
    Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .output()
}

fn done(output: Output) -> Result<(), AutostartError> {
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(AutostartError::Refused(said.trim().to_owned()))
}

pub(super) fn unit_text(program: &Path) -> Result<String, AutostartError> {
    let program = program
        .to_str()
        .filter(|program| program.starts_with('/') && !program.contains(char::is_control))
        .ok_or(AutostartError::Program)?;
    let mut quoted = String::with_capacity(program.len());
    for c in program.chars() {
        match c {
            '"' | '\\' => quoted.extend(['\\', c]),
            // A specifier of systemd.
            '%' => quoted.push_str("%%"),
            c => quoted.push(c),
        }
    }
    Ok(format!(
        "[Unit]\n\
         Description=sunnycloud folder sync\n\
         \n\
         [Service]\n\
         ExecStart=\"{quoted}\"\n\
         Restart=on-failure\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_starts_the_daemon_at_sign_in() {
        // Act
        let text = unit_text(Path::new(r#"/opt/my "100%" apps/sunnycloud-daemon"#)).expect("text");

        // Assert
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.contains(&r#"ExecStart="/opt/my \"100%%\" apps/sunnycloud-daemon""#));
        assert!(lines.contains(&"WantedBy=default.target"));
    }

    #[test]
    fn a_path_that_could_add_lines_to_the_unit_is_refused() {
        for path in ["/opt/a\nExecStart=/bin/sh", "relative/daemon"] {
            assert!(unit_text(Path::new(path)).is_err(), "{path}");
        }
    }
}
