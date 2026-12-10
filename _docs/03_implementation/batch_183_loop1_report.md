# Batch Report

**Batch**: 183
**Tasks**: AZ-3915_tray_autostart
**Date**: 2026-12-10
**Tracker**: AZ-3915 → In Testing (read back after the commit)
**Last cumulative review**: batches 180-182; next: batches 183-185

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3915_tray_autostart | Done; legs on stock GNOME, as a standard Windows user and with the whole daemon NOT-RUN | `src/desktop/daemon`: `tray` (new: what the icon shows, the menu's actions, the icon's thread), `autostart` (new: systemd user unit, Windows logon task), `launch` (new: starts the browser, the settings window, the file manager), `windows_com` (the COM apartment, taken out of the recycle bin code), `auth/browser`; `src/deny.toml` | 10 new | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Partial | `without_a_tray_the_daemon_still_answers` (no icon at the start, and lost later). By hand on Linux: a session bus that cannot be reached, and a session bus without a tray host: one log line each, the process lives and `status` answers. Stock GNOME itself: NOT-RUN(H-LIN); without the extension it has no owner of `org.kde.StatusNotifierWatcher`, which is the second case |
| AC-2 | Pass | `the_tooltip_names_the_state_and_the_folders_with_a_problem`, `the_menu_pauses_and_resumes_through_the_daemon_and_ends_it`. By hand with the real icon, on KDE (menu read and clicked over D-Bus) and on Windows 11 (menu read and clicked through window messages): the degraded folder, the hold, pause, resume, quit |
| AC-3 | Pass | `the_unit_starts_the_daemon_at_sign_in`. By hand with the real service manager: on, on again, started, off, off again; `systemd-analyze verify` clean; nothing left behind |
| AC-4 | Partial | `the_task_starts_the_daemon_when_this_user_signs_in`. By hand on Windows 11: registered without a prompt, read back, the program ran in the signed-in desktop session with normal priority, removed. The account there is an administrator; as a standard user with the same trigger: AZ-3883. A real sign-in with the daemon: AZ-3669. Windows 10: NOT-RUN |
| AC-5 | Pass | The menu test above opens a program that does not exist and goes on. By hand on Linux, from a process without any display variable: the program got the display from the session |

## Discovered during implementation

| What | Spec ref | Handling | Clear? |
|------|----------|----------|--------|
| A daemon started at sign-in has no `DISPLAY`: a browser or the settings window started by it would not open on Linux | AC-5 | Started through the user's service manager (`systemd-run --user`), directly when there is none. The browser at sign-in uses the same code | clear |
| A program started by the daemon would be stopped together with the daemon's unit | AC-3, AC-5 | The same change: it gets a unit of its own | clear |
| The tray library says nothing when the desktop has no tray host | AC-1 | The daemon asks the bus once and logs it | clear |
| The default priority of a Windows task is below normal, and programs inherit it | AC-4 | `Priority` 5 in the task | clear |
| `ksni` (Linux half of the tray library the design names) is under the Unlicense, a public-domain dedication | Constraints | An exception for this one crate in `deny.toml`, as `notify` has | clear |
| The folder of the programs depends on the packages | Flagged concern | Handover to AZ-3669: the settings program is looked for next to the daemon | open, Low |

## Code Review Verdict: PASS

Reviewed inline over the whole diff. No findings left.

## Test Suite

CI-parity: PASS. Linux: `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `audit.sh`, `rust-lint.sh`, `check-coverage.sh` (4,073 tests), the `vault`, `test-clock` and `test_hold` legs, all on the committed source. The Kotlin bindings are not touched. Windows, on the same source: daemon clippy clean, whole daemon suite green (193 unit, 19 integration).

## Commit

`[AZ-3915] Tray icon and start at sign-in`

## Next: AZ-3882 and AZ-3884 (spikes for the settings window); AZ-3906 waits for D25
