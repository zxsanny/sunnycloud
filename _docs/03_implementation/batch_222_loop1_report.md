# Batch Report

**Batch**: 222
**Tasks**: AZ-3980_ios_flutter_ui
**Date**: 2026-12-13
**Tracker**: AZ-3980 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3980_ios_flutter_ui | Done, device checks not run | `lib/src/ui/ios_parts.dart` (new), `diagnostics_row.dart` (moved out of `android_settings.dart`), `app.dart`, `backup_screen.dart`, `settings_screen.dart`, `albums_page.dart`, `messages.dart`, `backup_status.dart`, `main.dart`; `AppSettings.swift`, `StatusBridge.swift`; status channel contract 1.4.0; 18 section 5 | Flutter 61 pass, analyze clean; `ios-test.sh` 26 tests, 25 pass, 1 skipped (Keychain); `ios-build-app.sh` builds | none open |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 progress, access level, time left | Pass in widget tests | `ios_parts_test.dart`; IT-18-3 NOT-RUN(H-IOS) |
| AC-2 no claim for locked time | Pass in widget tests | the estimate starts again when the app comes back |
| AC-3 limited banner | Shared screen, already covered | `screens_test.dart`; the picker is NOT-RUN(H-IOS) |
| AC-4 iCloud opt-in off by default | Pass | `ios_parts_test.dart`, `StatusBridgeTests` |
| AC-5 no token in Dart | Shared channel types, already covered | `no_token_schema_test.dart` |

The iCloud switch is stored and nothing downloads yet: the download and its Wi-Fi and charging rule are AZ-3981,
which must read `AppSettings.icloudDownload`. The shared-lib edits are the exception module-layout grants AZ-3980.
The iPhone Settings screen was not looked at on a simulator (it needs a signed-in server).
