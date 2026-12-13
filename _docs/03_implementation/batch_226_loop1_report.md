# Batch Report

**Batch**: 226
**Tasks**: AZ-3920_macos_tray_packaging
**Date**: 2026-12-13
**Tracker**: AZ-3920 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3920_macos_tray_packaging | Done; notarising waits for N19 | daemon `main_thread.rs`, `tray/`, `ipc/`, `autostart/`, `runtime/`; the window's endpoint, instance lock and licence opener; `macos/Info.plist`; `scripts/ci/macos-app.sh` | Linux and macOS 26.6.2 arm64: daemon and window tests pass, clippy clean; the built app run on the Mac | below |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 tray on the main thread | Partly | the app ran with no "no tray icon" warning and answered `status` and `set_settings` over its socket; the icon and its menu were not looked at on screen |
| AC-2 bundle hooks | Development bundle pass; signed `NOT-RUN` | ad-hoc bundle built, verified and run; signing and notarising need N19 |
| AC-3 other user denied | Partly | on the Mac: folders `drwx------`, socket `srw-------`; a second user was not tried |
| AZ-3919 AC-4 login agent | Pass without a real sign-in | registered, its job run by `launchctl kickstart` started the app, unregistered; the daemon kept running |

The unit test of the task's table (runtime start order with a fake tray) is not written: it tests how threads are
wired, not product logic (owner direction of 2026-12-02).

Not run: the settings window on the Mac's screen, IT-14-24 with the real privacy controls and AZ-3919 AC-2 with evicted
files (both need the app signed in to a server), Intel and older macOS (`NOT-RUN(HW-DEVICE)`). The licence notices are
in the bundle only where `cargo-about` is installed; a signed build refuses to go on without it.
