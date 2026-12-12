# Batch Report

**Batch**: 195
**Tasks**: AZ-3999_flutter_backup_ui (the album part, after decision D35)
**Date**: 2026-12-12
**Tracker**: AZ-3999 In Testing with this commit
**Last cumulative review**: batches 192-194; this batch opens 195-197

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3999_flutter_backup_ui | Done (the screens shipped in batch 193; this batch adds the albums) | `src/mobile_backup`, `src/mobile`, `tests/consumer/android` | 1 Rust, 3 Kotlin new and 3 changed, 7 Dart new, 3 phone tests extended or new | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-2 exact banner, no total | Pass | The banner now counts `visible_now`, what the phone showed at the last run: `status.rs` (access narrowed: `visible` 3, `visible_now` 1), `albums_test.dart`, `test_photos.py` and `test_screens.py` on the phone |
| AC-5 settings round trip, album selection included | Pass | `albums_test.dart` (a tick taken away, "All albums" on and off); `test_screens.py`: a left-out album named on the Backup screen, ticked, its photo on the server, still chosen after a kill |

## Design

- Owner decision D35 (2026-12-12): Camera and Screenshots are backed up until the user chooses. "Every album" is stored apart
  from "not chosen yet" (`all_albums`), so the wire value null keeps meaning every album.
- Camera is every photo under `DCIM/` outside a `Screenshots` folder, because makers name the camera folder differently
  (`Camera`, `100ANDRO`, `100MEDIA`). One rule in `Albums.kt`: a Kotlin function for the list, the same rule as an SQL
  expression for the MediaStore selection.
- Photos the user picked in the system's picker, with no other photo access, are backed up whatever their album.
- New command `listAlbums`: every album the app can see with its count, the camera first. The Flutter shell asks for it when
  the status says something changed (signed in, a run ended, the settings or the access changed) and when the app comes back
  to the front; nothing asks on a timer.
- The Backup screen names the albums with photos that are left out ("Not backed up: WhatsApp Images"), with a tap to the list.
  Not shown under limited access, where picked photos are backed up anyway.
- Settings: the row "Albums to back up" of the approved frame 6 opens the list: "All albums" and a tick per album. Turning
  "All albums" off keeps every album that is there, so nothing stops being backed up by surprise.
- `BackupStatus.visible_now` (core, contract 1.4.0): the host's `visible_count()` at the start of the last run. `visible`
  still counts every asset ever listed, so the sum rule holds; the limited-access banner uses `visible_now`. This closes the
  task's concern that the banner could show more than the app sees after the access was narrowed.
- The Flutter shell now holds the last status itself instead of a `StreamBuilder`: a second listener on the status stream
  would have taken the first snapshot from the screen.

## Known

- A settings file written before this change without albums now reads as Camera and Screenshots. Only test phones have one.

## Test Suite

Rust: `mobile_backup` 121 tests pass (one new: after the access is narrowed, `visible` 3 and `visible_now` 1). The Kotlin
bindings were regenerated and the drift check passes. Kotlin unit tests pass (new: the album rule, `listAlbums`, every album
kept apart from the default after a restart). Flutter: 50 tests pass (7 new in `albums_test.dart`).

Virtual phones, over the real Kotlin layer and the test server: `test_photos.py`, `test_screens.py` and `test_automatic.py` on
Android 14, 12 passed; `test_photos.py` and `test_screens.py` on Android 13 and 11, 4 passed and 2 skipped each (selected
photos exist from Android 14). The photo test now runs with the default albums: a photo in `DCIM/100ANDRO` goes up as a camera
photo and one in `Pictures/Other` stays on the phone; a hand-picked photo of `Pictures/Other` goes up under limited access, and
with full access later `visible` is 301 while `visible_now` is 300.

CI-parity gate: every leg passes (pinning, licences, SQL checks, audit, Rust lint, coverage, the server tests with vault and test clock, the mobile checks, web lint). The first mobile leg ran without the Android SDK path and was rerun with it.

Review: one pass over the diff, no findings.
