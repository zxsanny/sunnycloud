# Batch Report

**Batch**: 225
**Tasks**: AZ-3919_macos_platform_fs_launchagent
**Date**: 2026-12-13
**Tracker**: AZ-3919 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3919_macos_platform_fs_launchagent | Code done; two checks wait for AZ-3920 | `platform_fs/linux` to `platform_fs/unix` with `macos.rs`, `mac_trash.rs`; `pairs/access.rs`; `autostart/macos.rs`; `local_changes/watcher.rs`; `sc_config` table; 14 §5, 14 `tests.md`, helper 01, AZ-3912 and AZ-3920 specs | Linux: daemon lib 359 passed, 1 ignored; macOS 26.6.2 arm64: all daemon tests pass, lib 251, swapper ST-14-1 pass, trash on a second APFS volume pass | below |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 safe writes on APFS | Pass | `tests/platform_fs_swapper.rs` on the Mac |
| AC-2 dataless placeholders | Partly | the flag test and the refused read and trash are in code; the spike measured the flag on evicted files; no pair with evicted files was synced on the Mac (needs the daemon running there) |
| AC-3 access denied and recovered | Pass without the real privacy controls | `control/tests/access.rs` (mode 000, Linux), `pairs/access.rs` (manual clock, both); the real refusal is `NOT-RUN` until AZ-3920 |
| AC-4 LaunchAgent | NOT-RUN | compiles and links `SMAppService`; needs the signed bundle of AZ-3920 |

Found and fixed on the way: on macOS the file watcher dropped every change when the pair's root was reached through a
link (FSEvents reports real paths); it now watches the real path.

Intel Macs and older macOS: `NOT-RUN(HW-DEVICE)`. The macOS tray icon and local endpoint are AZ-3920.
