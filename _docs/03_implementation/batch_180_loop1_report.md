# Batch Report

**Batch**: 180
**Tasks**: AZ-3905_change_applier
**Date**: 2026-12-10
**Tracker**: AZ-3905 → In Testing (read back after the commit)
**Last cumulative review**: batches 177-179; next: batches 180-182

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3905_change_applier | Done; server leg NOT-RUN | `src/desktop/daemon`: new `change_applier/`, `local_index` (kept rows), `pair_worker` (shared lock, download), `platform_fs` (create folder, rename without replacing, seal, stale temp files) | 39 of the applier, 1 of them on the real disk, 6 of the file layer on the real disk | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Pass | `files_with_a_change_of_their_own_keep_their_rows_until_it_is_sent`, `an_edit_during_the_download_is_not_replaced` |
| AC-2 | Pass | `a_remote_delete_goes_to_the_trash`, `without_a_trash_the_file_stays_and_is_marked`; the real trash is covered by AZ-3892 and AZ-3893 |
| AC-3 | Pass | `content_that_does_not_match_never_gets_the_name`, `a_stop_before_the_rename_leaves_the_old_file_and_is_made_up_for` |
| AC-4 | Pass | `the_entry_is_written_before_the_file_gets_its_name` |
| AC-5 | Pass | `an_edit_inside_a_folder_moved_elsewhere_lands_on_the_same_file`, two devices |
| AC-6 | Pass | `local_deletes_taken_back_are_downloaded_again`, 200 files |
| AC-7 | Pass | `a_row_that_waits_holds_nothing_else_back_and_survives_a_restart`, `a_local_rename_and_a_local_delete_are_not_undone_by_older_rows` |
| AC-8 | Pass | `a_file_has_its_original_date_on_the_other_computer`; on the real disk in `disk.rs` |

IT-14-3, IT-14-5, IT-14-22 and ST-14-4 against the real server need the server stack: NOT-RUN. They belong to the pipeline task AZ-3670.

## Discovered during implementation

| What | Spec ref | Handling | Clear? |
|------|----------|----------|--------|
| The entry is written before the rename (AC-4), so a stop in between left an index that says more than the disk: a new file looked deleted by the user, and the delete would have gone to the server | AC-3, AC-4 | The old entry is kept with the row until the rename is done; `recover` puts it back. AC-3 now says what the entry holds after the stop | clear |
| A row read before an upload of the same file ended could put older content back | AC-7 | `PairLink`: such a row waits for the next poll | clear |
| A folder deleted here that the server still needs stayed missing on this disk | — | The worker makes it again (finding 1 of the cumulative review 177-179) | clear |
| Files deleted elsewhere while this device was offline for 91 days: FT-P-14 expects them to disappear here, AZ-3906 AC-4 and `system-flows.md` upload them again | AZ-3906 | Operator row D25, card in `az-3906-first-sync-merger/decisions.md` | open |

## Code Review Verdict: PASS

Reviewed inline over the whole diff. Found and fixed in the review: a file with a local change was downloaded on every run only to be discarded (Medium, Perf); an unfinished download was not settled when the root was missing at the start (High, Bug); a folder made again although the applier had removed its entry meanwhile (Low, Bug). No open finding.

## Test Suite

CI-parity: PASS. Linux: `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `audit.sh`, `rust-lint.sh`, `check-coverage.sh` (4,046 tests), the `vault`, `test-clock` and `test_hold` legs; the Kotlin bindings are not touched. Line coverage of `change_applier/` is 92.8 % in all (882 of 950 lines). Windows: daemon clippy clean, whole daemon suite green (168 unit, 16 integration), the applier on the real NTFS disk included

## Commit

`[AZ-3905] Change applier: server changes reach the local files`

## Next: AZ-3906 waits for D25; AZ-3907 (placeholders, locks, hash budget)
