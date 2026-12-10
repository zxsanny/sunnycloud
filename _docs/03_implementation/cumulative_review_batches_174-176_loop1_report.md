# Cumulative review, batches 174-176 (loop 1)

**Date**: 2026-12-10
**Range**: `50307ec` (after the review of batches 171-173) through batch 176
**Batches**: 174 (AZ-3881 100,000-file gate, measurements only), 175 (AZ-3893 Windows file layer), 176 (AZ-3894 watcher, scanner, settler, rules)
**Verdict**: PASS (no findings)

## Cross-batch checks

- **One canonical path.** The scanner and the delete guard read the disk only through `PlatformFs`, so the Windows layer of batch 175 serves both without a second walk. The daemon's own files are skipped by the two names their owners define (`TEMP_PREFIX`, `SENTINEL_NAME`); neither is spelled twice.
- **Contracts.** `PlatformFs` gained one method (`is_network`), present in all three implementations. The index has one new read (`entries`) next to `entries_under`; no schema change.
- **Privacy.** No log line above DEBUG in the new code carries a user's path or file name.
- **Config.** `desktop_wake_gap` closes the open points in `sc_config` and `sc_clock`. Component 14 and helper 03 still write the desktop keys with a dot; helper 01 is the table of real names.
- **Dependencies.** `windows`, `windows-core` (175), `ignore` and the first use of `notify` (176). One licence exception, for `notify` alone.
- **File length.** No touched Rust file passes 450 lines.

## Carried items

- The daemon does not start `LocalChanges` yet: the pair worker (AZ-3901) does, and with it come the blackbox legs of AZ-3894 (AC-2, AC-4 server half, AC-7 load, AC-8 idle CPU).
- exFAT roots cannot be opened on Windows, and NTFS reports a folder's own time stamp once after a listing; both are recorded in component 14 or the batch reports.
