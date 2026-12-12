# Batch Report

**Batch**: 197
**Tasks**: AZ-3673_pipeline_android_camera_backup
**Date**: 2026-12-12
**Tracker**: AZ-3673 In Testing with this commit
**Last cumulative review**: batches 192-194; 195-197 reviewed next

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3673_pipeline_android_camera_backup | Done; most of it was already proved by earlier tasks | `src/mobile_backup/tests`, `scripts/ci`, `.github/workflows/ci.yml`, docs | 1 Rust test, the caller check extended | None |

The task is the end-to-end check of the phone's camera backup. Following the owner's testing direction (2026-12-02: only
our own core logic, no new integration-layer tests), the gaps were closed in the core and in the source check.

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 new photos back up, with `client_meta` | Pass | Phone: `test_automatic.py` (photos arrive with the app closed; a large video in the background), `test_app.py` (100 photos), `test_screens.py` (the count on the screen moves). Core: `routing.rs` (every commit carries `client_meta` and the file time). Not run as one push of 20 photos and 2 videos |
| AC-2 every trigger, one loop | Pass | Phone: `test_automatic.py` (a missed photo arrives at the next catch-up), `test_large_backup.py`, `test_first_sync.py`. Wiring: `mobile-check-callers.sh` now proves app open, photo trigger, catch-up and the large backup reach `backUp` → `BackupRunner` → `runBackup`; `mobile-check-one-uploader.sh` forbids any other caller. Core: `visible_diff.rs` catch-up |
| AC-3 kills do not duplicate | Pass | Phone (on demand): `test_first_sync.py`, ten kills, one file per photo, at most 1% hashed again (run at 50,000 photos, batch 190). Core: `hash_ahead.rs` (a restart hashes nothing twice) |
| AC-4 pauses and skips | Pass | Core: `wire_errors.rs` (507 on a block and on a batch pauses with the quota reason; metered network with Wi-Fi only pauses before any call; a file gone while hashed), `edits_and_pending.rs` (an asset gone between listing and upload is skipped). Phone: `test_automatic.py` waits for the connection and charger of the settings |
| AC-5 reinstall sends nothing twice | Pass | Phone: `test_reinstall.py` (same files, under 2 MB in all for 202 files). Core: `reinstall.rs` (six tests) |
| AC-6 every operation has a caller | Pass | `scripts/ci/mobile-check-callers.sh` (was the sign-in check of batch 196) gains the backup chain and the status EventChannel; seeded breaks (catch-up asking the wrong trigger, the large backup not calling `backUp`, `publish` not sending the snapshot) each made it fail. That `run_backup` reads the source and uploads: the core tests |
| AC-78 open app and background at once | Pass | New core test `one_run.rs` `the_open_app_and_the_background_starting_at_once_leave_one_file_per_new_photo_in_twenty_rounds` (20 rounds, a new photo each, one file per photo, the other run skipped or finding nothing, one checkpoint row per photo). `two_processes.rs` (two processes, one file per asset, same `client_key`). Phone: `test_automatic.py`, 10 rounds of 100 photos with the app opening |

## Test Suite

`mobile_backup` 123 tests pass; Rust lint (clippy, fmt, SQL offline data) passes; the caller check passes. No phone run:
nothing on the phone changed.

Review: one test, one source check and docs; read once, no findings.
