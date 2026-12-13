# Design decisions: az-3920-macos-tray-packaging

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| D1 | The macOS login agent only opens the application and ends, instead of being the daemon | reversible: yes (`src/desktop/daemon/macos/com.zxsanny.drive.daemon.plist`, `autostart/macos.rs`); if wrong: the daemon does not start at login, nothing is lost; standard: a launcher agent; why: unregistering an agent that is the daemon stopped it (measured), against 14 §5; cost: no restart after a crash on macOS, which the Windows logon task has not either | put `KeepAlive` back and drop `--at-sign-in` | 2026-12-13 |
| D2 | The macOS endpoint is `~/Library/Application Support/sunnycloud/daemon.sock` | reversible: yes, nothing is released; standard: the daemon's state folder, private by the system's default; the same two-folder check as Linux | change `runtime_dir` in the daemon and the window | 2026-12-13 |
