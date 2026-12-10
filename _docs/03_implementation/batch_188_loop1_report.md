# Batch Report

**Batch**: 188
**Tasks**: AZ-3993_kotlin_asset_source
**Date**: 2026-12-10
**Tracker**: AZ-3993 → In Testing
**Last cumulative review**: batches 183-185; the one for 186-188 follows this batch

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3993_kotlin_asset_source | Done | `src/mobile` (Kotlin, Dart, manifest), `src/mobile_backup`, `tests/consumer/android` | 2 Rust, 2 Kotlin, 2 on the phone | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 limited access, older picks | Pass | Phone, API 34: 20 of 300 photos shared, 20 uploaded; 10 older ones shared, 30 files on the server; `visible` is 20, then 30 |
| AC-2 denied, then full | Pass | Same test: `Paused`, level `DENIED`, still 30 files; then `FULL` and 300 files |
| AC-3 pending and trashed | Pass | Phone: not uploaded while pending or trashed, uploaded once final |
| AC-4 original with location | Pass | Phone: the downloaded file equals the photo with its Exif GPS; without the permission the copy has the same length, no coordinates, and `location_redacted` is true |
| AC-5 vanished | Pass | Phone: `open_read` of a photo whose file was deleted is `NotFound`; the core's `skipped_gone` is `an_asset_gone_between_listing_and_upload_is_skipped_and_the_run_goes_on` |
| AC-6 chosen albums | Pass | Phone: a third album is never uploaded |

## Design

- The change token is the MediaStore version, the generation and the row id: rows of one generation never split across a
  page, and after a rebuild of the phone's photo database the listing starts over (the photos are hashed again and nothing is sent, see below).
- `requestPhotoAccess` asks for photos, videos and their location in one request.
- A photo is opened again for every read of at most 2 MiB: the core never tells the host that it is done with a file.

## Found while doing it

- **A waiting photo could be lost for good.** Narrowed access while photos were still waiting marked them `skipped_gone`, and
  nothing looked at them again after the access was widened. The visible-id diff queues them again now
  (`a_waiting_photo_that_was_unshared_is_backed_up_once_it_is_shared_again`, red before the fix).
- **A waiting photo could be uploaded after the user had put it into the trash or deselected its album.** `open_read` applies
  the filters of the lists now.

- **An unchanged photo could come back on the server.** MediaStore gives a photo a new token for a change such as "favourite",
  and all photos after a rebuild of its database. Each was sent again under its name, so a photo the user had moved or deleted on
  the server would have appeared again. After hashing, the same content as before sends nothing now
  (`an_uploaded_asset_listed_again_with_the_same_bytes_sends_nothing`, red before the fix).

## Left to others

- Which albums are backed up before the user chose any: today all of them; the approved frame shows Camera and Screenshots.
  It is the owner's decision and belongs to the settings screen (flag in AZ-3999).
- After two refusals Android shows no dialog any more: the screen has to lead to the system settings (flag in AZ-3999).
- The dialog itself and the picker are Android's; the test grants what they would grant.

## Code Review Verdict: PASS

Reviewed inline. Fixed on the way: exception texts of the photo source went into the log; one photo without a name failed the
whole listing. `asset_repo.rs` is at 476 of 500 lines: the next change there splits it.

## Test Suite

Phone tests (8): all pass on API 34; 7 pass and 1 is skipped on API 33 and 30, where selected photos do not exist.
All 11 legs of the local CI gate, `mobile-check-bindings.sh`, `mobile-test.sh` (44 Kotlin, 21 Dart) and the release APK build: PASS.
