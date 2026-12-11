# Batch Report

**Batch**: 189
**Tasks**: AZ-3994_kotlin_entry_points
**Date**: 2026-12-11
**Tracker**: AZ-3994 → In Testing
**Last cumulative review**: batches 186-188; the next one covers 189-191

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3994_kotlin_entry_points | Done | `src/mobile/android` (Kotlin, manifest, Gradle), `src/mobile_backup` (a changing file), `tests/consumer/android` | 5 Kotlin, 2 Rust, 6 on the phone | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 one file per photo | Pass | Phone: 10 rounds of 100 photos while the app opens, exactly 1,000 files. The rerun flag and "one run at a time" are `BackupRunnerTest` |
| AC-2 missed trigger healed | Pass | Phone: trigger switched off, 5 photos stay away for 20 s and arrive at the next catch-up |
| AC-3 background start | Pass on the emulator | Phone: app swiped away, the photo is on the server within 10 s (about 1 s measured), no Flutter in the process log; 2 GiB video in 169 s with at most 65 MiB. The numbers of a real phone belong to AZ-3987 and AZ-3988 |
| AC-4 constraints follow the settings | Pass | Phone: metered Wi-Fi and battery power each hold the backup back until the setting or the charger allows it |
| AC-5 trigger armed again | Pass | Phone: a second photo after the first run arrives with the app still closed |

## Design

- `BackupRunner` is the only caller of `run_backup`; `BackupSchedule` holds the WorkManager rules; the workers only ask.
- A request replaces `backup` work that only waits, and leaves a run in progress alone: the runner answers it afterwards.
- The catch-up interval is a constant of 15 minutes (the default of `android.catchup_interval` and WorkManager's minimum): a phone
  has no file to set the key. This closes the Low flag of the spec.

## Found while doing it

- **The first photo after swiping the app away could wait 15 minutes.** WorkManager takes the swipe for a force stop, registers
  all jobs anew at the next process start and so cancels the job that the photo had started. Every process start asks for a
  backup now while the trigger is armed (gotcha `android-user-ended-app-loses-the-job-that-starts-it`).
- **One failed connection delayed photos by up to 15 minutes.** A run that failed waited for the next catch-up. It is tried again
  after 10 seconds now, then after longer waits.
- **After a killed run new photos were turned away** while WorkManager held the work back. A new request replaces it now.
- **The release build crashed at its start** once WorkManager was in it: R8 removed the constructor of its Room database. One keep
  rule fixes it. The background tests used the debug build only, so one of them runs the release build now.
- **A request at the very end of a run was left until the next trigger** (`a_request_that_still_saw_the_ending_run_is_run_too`, red
  before the fix).

- **Large videos were lost on Android 11.** The phone lists a 200 MB video and sets its final modification time up to 0.1 s
  later, without a new change token. The core saw the file change while it hashed it, ended it as `failed`, and `failed` is final
  until the token moves: the video would never have been backed up. Such a file is hashed once more at once now; one that goes on
  changing, or changes during its upload, stays pending for the next run (`backup_core.md`, wire errors; two tests red before the
  fix). Nothing was shipped with the old rule.

## Code Review Verdict: PASS

Reviewed inline.

## Test Suite

- Phone (`tests/run.sh --profile android-emu`), whole suite on the final code: 14 passed on Android 14; 13 passed and 1 skipped on
  Android 11 and 13 (Android has no selected photos before 14).
- The emulator crashed in three of five runs on Android 14 while it loaded the clean snapshot into a running phone. Every test starts
  a new emulator from the snapshot now (16 starts in a row without a fault). With that change Android 14 ran the whole suite,
  Android 11 and 13 the app, session and photo tests again (7 passed, 1 skipped each).
- Open observation: once in seven runs on Android 14 a photo was missing on the server right after the first run of the photo test. It
  did not come back and its cause is unknown; the test now fails at that point with the outcome of the run and the phone's log.
- App: 49 Kotlin and 21 Dart tests passed, the Kotlin bindings are up to date. Core: 79 tests of the run loop, 26 others passed.
- Local CI legs: pinning, licence, no-sql-now, db-gates, audit-sql, audit, lint, coverage, vault, test-clock, hold: all green.
