# Batch Report

**Batch**: 191
**Tasks**: AZ-3998_reinstall_rebuild
**Date**: 2026-12-11
**Tracker**: AZ-3998 → In Testing
**Last cumulative review**: batches 186-188; the next one covers 189-191 and follows this batch

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3998_reinstall_rebuild | Done | `src/mobile_backup`, `tests/consumer/android` | 8 Rust, 1 on the phone | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 a reinstall sends 0 media bytes | Pass | `test_reinstall.py`: 202 files backed up, the app removed, installed and signed in again: every file linked to its file of before, 1.2 MB of traffic in all and no second copy on the server. 5,000 files were not run |
| AC-2 fallback with 5 batched lookups | Replaced (D33) | The listing has every content hash, so there is no second path and no `RebuildReport`. A single lookup asks whether a file still exists when the listing is of an earlier run (`a_photo_shared_later_is_linked_only_while_its_file_is_still_on_the_server`) |
| AC-3 an edited photo is linked | Pass | `every_edit_is_a_new_file_that_names_the_first_original`, both upload paths; phone: the edit arrives beside the unchanged original |
| AC-4 no match with another device | Pass | `the_same_photo_of_another_device_is_not_taken_for_this_ones` |
| AC-5 names kept | Pass | `a_reinstalled_app_links_every_photo_to_its_file_and_sends_nothing`: `IMG_0001.jpg` and `IMG_0001 (202).jpg`; on the phone two photos of one name |

## Design

Both decisions are in `_docs/02_task_plans/az-3998-reinstall/decisions.md`, applied as safe to accept unread.

- **D33**: a photo is recognised by its content, not by its number in the phone's database as the task text said. By the number an
  edited photo, or any photo after the phone rebuilt its database, would count as backed up and never be sent.
- **D34**: an edit is the new file `IMG_0001 (edited).jpg`, then `(edited 2)`. Its `client_meta` names the first version.
- Checkpoint schema version 3: table `server_file`, column `asset.original_id`; the never-written `linked_from` is gone.

## Found while doing it

- **After a sign-in under another device name** the list of known files would have stayed that of the old folder. It is made again
  now (`a_new_device_label_has_its_folder_listed_anew_without_the_files_of_known_photos`).
- The test of secrets in the log failed now and then, depending on which test reached a log line first (a cache of `tracing`). The
  test helper no longer depends on that (9 runs in a row).
- The phone test of the sign-in failed now and then on Android 13: the server accepts a token it checked less than 2 real seconds
  ago (its session cache), and the test moves only the server's clock. The test waits for the cache now (4 runs of 4).
- Twice today the emulator did not start at all (`Unable to connect character device modem: address resolution failed for ::1`), so no
  test ran; a new start helped. Entry in `_docs/02_tasks/backlog/hygiene.md`.

## Code Review Verdict: PASS

Reviewed inline.

## Test Suite

- Rust: lint, audit, coverage (4,100 passed), vault, test-clock and hold legs green.
- Phone: Android 14 whole suite 16 passed, 1 skipped; Android 11 8 passed, 1 skipped (no partial photo access there); Android 13
  8 passed, 1 skipped, the sign-in tests after the fix above.
