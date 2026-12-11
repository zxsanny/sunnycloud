# Batch Report

**Batch**: 190
**Tasks**: AZ-3995_first_sync_job
**Date**: 2026-12-11
**Tracker**: AZ-3995 → In Testing
**Last cumulative review**: batches 186-188; the next one covers 189-191

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3995_first_sync_job | Done | `src/mobile/android` (Kotlin, manifests), `src/mobile/lib` (command), `scripts/ci`, `tests/consumer/android` | 3 Kotlin, 1 Dart, 2 on the phone | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 the right mechanism per Android version | Pass | Phone, 5,000 photos: user-initiated job on Android 14 (290 s), `dataSync` service on Android 11 (273 s) and 13 (366 s), each with "Backing up n of 5,000"; a photo added afterwards was backed up by itself with neither a notice nor such work |
| AC-2 one uploader in the sources | Pass | `scripts/ci/mobile-check-one-uploader.sh`, a step of the CI job `mobile`; a seeded upload route, HTTP client and second caller each made it fail |
| AC-3 ten kills | Pass | On demand, 50,000 photos (11 GB) on Android 14 in 87 minutes: ten kills between 4,275 and 36,269 photos, Android started the work again each time, no stored hash was lost, 50,000 files and no duplicate on the server |
| AC-4 memory | Pass | The same run: at most 53 MiB in the background (limit 150 MB), growing by 5 MiB per hour over the longest stretch (limit 10). With the debug app open on the screen it is 209 MiB, which AC-52 does not limit |
| AC-5 throughput | Waived | All hardware performance budgets are waived (`gap-decisions.md` row 38) and no WAN shaper exists. For information: 2.1 MB/s over the whole run, with the waits after the kills |

## Design

- `LargeBackup` starts only with the command `startLargeBackup`. Android 14 and later: `LargeBackupJob`, a user-initiated job without
  a time limit. Before: `LargeBackupWorker` with a `dataSync` foreground service; where Android refuses the service after a restart in
  the background, it goes on in runs of 9 minutes.
- It uses the one `BackupRunner`: while an automatic run goes on, the large backup waits for it.
- The notification permission is asked for after the start. Without it the backup runs unseen.
- The tap of the phone tests is a receiver of the debug build that only adb can reach (`LargeBackupTap`). The button itself is AZ-3999.

## Found while doing it

- **A backup that Android stopped at the wrong moment blocked every later one** until the app's process ended. A worker cancelled
  while it took the runner's lock never gave it back; on the phone the large backup then waited behind it for good
  (`a_run_that_android_stops_while_it_takes_its_turn_leaves_the_runner_free`, red before the fix). The rule came with this batch,
  nothing was pushed with it.
- **A backup paused for the network waited for the next photo.** When the Wi-Fi went away after a run had started, the run ended as
  done. Both backups try again now.
- **Each read of a photo left an open stream to the garbage collector** ("A resource failed to call close" in the log). Photos are
  read with `pread` now.
- **Android brings a killed job back later and later**, and on a phone nobody uses it can take 15 minutes (gotcha
  `android-job-after-a-kill-waits`). The test uses the phone while it waits.
- **The first run ended with a failed reset of the test stack**, after the test itself had passed: deleting 11 GB took 64 s and the
  harness allows 60. The server was healthy. `E2E_RESET_BUDGET_SECONDS` raises that limit for this run.

## Code Review Verdict: PASS

Reviewed inline.

## Test Suite

- Phone, on the final code: the whole suite on Android 14 (15 passed, the on-demand test skipped), the large and the automatic backup
  on Android 11 and 13 (7 passed each). The 50,000-photo run on Android 14 separately (95 minutes).
- App: 52 Kotlin and 22 Dart tests passed, the Kotlin bindings are up to date, one uploader in the sources.
- No Rust file is part of this batch, so the Rust legs run with the next one.
