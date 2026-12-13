# Batch Report

**Batch**: 219
**Tasks**: AZ-3979_ios_background_scheduling
**Date**: 2026-12-13
**Tracker**: AZ-3979 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3979_ios_background_scheduling | Done, device checks not run | `BackupHost/` (`BackupRunner`, `BackgroundBackup`, `PhotoLibraryWatcher`), `BackgroundBackupTests`, `FakeCore`; 18 section 5 | `ios-test.sh` on the owner Mac: 22 tests, 21 pass, 1 skipped (Keychain) | BGTaskScheduler registration and the photo observer have only been compiled: there is no app target yet |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 every trigger uses the shared loop | Pass over a fake core; debug trigger command NOT-RUN(H-IOS) | `testEachTriggerRunsTheSharedBackupWithItsKind` |
| AC-2 expiry stops the run cleanly | `cancel()` once, task completed after the run: pass over a fake core; checkpoint and re-sent block are the shared core's; NOT-RUN(H-IOS) | `testAnExpiredWindowCancelsOnceAndCompletesAfterTheRunReturned` |
| AC-3 arrival times recorded | Written by `BackgroundArrivals`; real arrivals NOT-RUN(H-IOS) | the expiry test reads the line |
| AC-4 one run at a time (IT-18-9) | A second run is skipped: pass over a fake core; 100 server files NOT-RUN(H-IOS) | `testAWindowDuringARunIsSkippedAndDoesNotRunLater` |

Choices made here (18 section 5): the trigger of each background task, no deadline (expiry calls `cancel()`), and a
foreground request made during a run is run after it, as on Android, so opening the app while iOS ends a background
window still backs up.

Left for the app target (AZ-3980): registering the tasks at launch, the two `Info.plist` identifiers, the network
policy and settings, and an iOS `TrustStore` (no task spec names it).
