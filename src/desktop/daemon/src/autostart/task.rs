use std::path::Path;

use super::AutostartError;

/// The logon task of one user. A trigger without that user's id needs an administrator.
pub(super) fn task_xml(program: &Path, sid: &str) -> Result<String, AutostartError> {
    let program = program
        .to_str()
        .filter(|program| !program.contains(char::is_control))
        .ok_or(AutostartError::Program)?
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    // PT0S: without it the scheduler ends the program after three days. Priority 5 is the normal one; the default
    // is lower, and the browser and the settings window would inherit it.
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger>
      <UserId>{sid}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{program}</Command>
    </Exec>
  </Actions>
</Task>
"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_task_starts_the_daemon_when_this_user_signs_in() {
        // Act
        let xml = task_xml(Path::new(r"C:\R&D <x>\daemon.exe"), "S-1-5-21-7").expect("xml");

        // Assert
        assert!(xml.contains(r"<Command>C:\R&amp;D &lt;x&gt;\daemon.exe</Command>"));
        assert_eq!(xml.matches("<UserId>S-1-5-21-7</UserId>").count(), 2);
        for part in [
            "<LogonTrigger>",
            "<LogonType>InteractiveToken</LogonType>",
            "<RunLevel>LeastPrivilege</RunLevel>",
            "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
        ] {
            assert!(xml.contains(part), "{part}");
        }
    }
}
