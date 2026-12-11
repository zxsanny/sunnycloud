# Batch Report

**Batch**: 193
**Tasks**: AZ-3999_flutter_backup_ui, everything except the album selection
**Date**: 2026-12-11
**Tracker**: AZ-3999 stays In Progress until the albums are done (decision D35 is open)
**Last cumulative review**: batches 189-191; the next one covers 192-194

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3999_flutter_backup_ui | Partial: the albums wait for D35 | `src/mobile`, `src/mobile_backup`, `src/sync-core`, `src/sync-core-proto`, `tests/consumer/android` | Dart widget tests, 2 Rust, 1 Kotlin extended, 3 new on the phone | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 status shown faithfully | Pass | `screens_test.dart` |
| AC-2 exact text under limited access | Pass | `test_screens.py`: 20 of 300 photos shared, the exact text, no total on the screen, a tap opens the system's picker, ten more photos are uploaded and the text says 30. The choice in the picker is made by the call the picker itself makes |
| AC-3 http address refused | Pass | `test_app.py` with the release build: the message, no packet to the address, then the https address opens the browser |
| AC-4 pauses and denied access | Pass | `screens_test.dart` |
| AC-5 settings | Partial | `test_screens.py`: a switch survives a kill of the app. The album selection is missing |
| AC-6 no token in Dart | Pass | `NoTokenCrossingTest`, over the new fields too |

## Design

- Sign-in screen while signed out, else the two tabs. iOS and the battery help add their settings sections through `PlatformParts`.
- D36: the last backup time, the account name and the storage of a full account are new optional fields. One request at the connect
  (`GET /api/v1/accounts/me`) gives the name and the root folder; before, it asked for the root folder alone.
- The phone's folder on the server gets the phone's model as its name.
- After two refusals of the photo access the app opens its page in the system settings, because Android shows no dialog any more.
- The two debug-only receivers that played taps are gone: the phone tests type and tap on the real screens.

## Found while doing it

- **The progress on the screen stood still during a backup.** The phone sent its status only when a run started and when it ended,
  so the count did not move in between, and a start before the photos were counted read "No photos to back up yet" until the end.
  `BackupRunner` now sends it every 2 seconds while a run goes on. Found by the large-backup test on Android 13, which failed
  twice because the button never came.

## Known

- `visible` counts what was ever listed, so after the access is narrowed the number can be too high. It is fixed with the albums.
- No phone test uses Appium any more (`hygiene.md`, entry 4).

## Code Review Verdict: PASS

Reviewed inline.

## Test Suite

Virtual phones: the whole Android suite on Android 14 (19 passed) before the progress fix; after it the screens, the large and the
automatic backup on Android 14 (10 passed), 13 and 11 (9 passed, 1 skipped each: selected photos exist from Android 14). The other
tests of the sign-in, the sessions and the reinstall were not repeated after that fix, which touches `BackupRunner` only. The three
mobile CI checks and the eleven Rust checks of CI passed.
