# Batch Report

**Batch**: 221
**Tasks**: AZ-4628_ios_app_host
**Date**: 2026-12-13
**Tracker**: AZ-4628 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4628_ios_app_host | Done, device checks not run | `src/mobile/ios/Runner*`, `Flutter/*.xcconfig`; `BackupHost/` (`StatusBridge`, `IPhoneBackup`, `AppSettings`, `SystemTrustStore`, `BackupRunner`); `scripts/ci/ios-build-app.sh`; 18 section 5 | `ios-test.sh` on the owner Mac: 26 tests, 25 pass, 1 skipped (Keychain); the app built and launched on a simulator | Commands that need a screen (sign-in sheet, photo access, diagnostics) were not exercised |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 builds and starts | Pass | simulator launch shows the sign-in screen |
| AC-2 channel speaks the contract | Pass for the covered fields and errors | `StatusBridgeTests`; the launched app reads the snapshot |
| AC-3 every entry point runs the one loop | Partly: app open logged a run (`NotSignedIn`); observer, background tasks NOT-RUN(H-IOS) | simulator log |

Found while running: a build without any signature cannot use the Keychain (-34018), so `ios-build-app.sh` signs to
run locally. The simulator library is arm64 only, so the app excludes the Intel simulator.

Not done here: the app icon and launch image are Flutter's placeholders; the licence notices bundled on iOS are the
ones `mobile-build-native.sh` wrote for Android; signing with a developer team and a real iPhone.
