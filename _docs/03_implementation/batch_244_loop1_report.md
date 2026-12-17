# Batch Report

**Batch**: 244
**Tasks**: AZ-3674_pipeline_ios_photo_backup
**Date**: 2026-12-17
**Tracker**: In Testing with this commit
**Last cumulative review**: batches 240-242

Verification-only batch: the pipeline code was built by the 19 dependency tasks (AZ-3973 to AZ-3982, AZ-3990, AZ-3991, AZ-3966, AZ-3968, AZ-3664, AZ-3655, AZ-3656, AZ-4024). This batch verifies the wiring (AC-5) and runs the shared crate's tests.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3674_pipeline_ios_photo_backup | Done (code) | 0 (all built by dependency tasks) | 104 Rust (mobile_backup), 10 Swift (BackupHost) exist | Hand checks incomplete: burst, kill during a run, reinstall |

## AC Coverage

| AC | Verification |
|----|-------------|
| AC-1 (sign-in) | Seen on iPhone 13 Pro 2026-12-14: sign-in through Google on drive.zxsanny.com |
| AC-2 (triggers) | Seen: app open, background runs. NOT SEEN: a burst photo (needs owner on the phone) |
| AC-3 (expiry and kill) | Expiry: `BackgroundBackupTests` + `BackupRunner.cancel()` path. Kill during a run: NOT SEEN on device (needs owner) |
| AC-4 (iCloud and reinstall) | iCloud opt-in download: code in `ICloudDownload` + `ICloudDownloadTests`. Reinstall: NOT SEEN on device (needs owner) |
| AC-5 (production callers) | PASS — verified through code review: `AppDelegate` → `IPhoneBackup.launched()` → triggers (app open, foreground, `BGProcessingTask`, `BGAppRefreshTask`) → `BackupRunner.run()` → `BackupCore.runBackup()`; expiry → `BackupRunner.cancel()` → `BackupCore.cancel()`; `BrowserSignIn.signIn()` → `BackupCore.exchangeCode()`; `PhotoAssetSource` passed as `ForeignAssetSource` to Rust |

## Rust test suite

`cargo test -p mobile_backup --locked`: 104 passed, 0 failed (the shared crate that Swift calls through UniFFI).

## Swift tests

Not runnable on this machine (Linux). The Mac checkout is behind (`369796a`, before the iOS code). Tests exist in `MobileBackup/Tests/`: `BackupCoreSmokeTests`, `BackgroundBackupTests`, `KeychainSessionStoreTests`, `ICloudDownloadTests`, `PhotoAssetSourceTests`, `StatusBridgeTests`.

## Remaining hand checks (need the owner on the iPhone)

1. A burst photo: does it back up as one photo or several?
2. Kill the app during a backup run: does the next run resume without duplicates?
3. Delete and reinstall the app: does 0 bytes get re-sent?

These are the last three items of the implementation notes (2026-12-15) and cover sub-scenarios of AC-2, AC-3 and AC-4.

## Code Review Verdict: PASS

No code changes in this batch. The wiring was verified by reading `AppDelegate.swift`, `IPhoneBackup.swift`, `BackupRunner.swift`, `BackgroundBackup.swift`, `BrowserSignIn.swift` and the existing test suite.
