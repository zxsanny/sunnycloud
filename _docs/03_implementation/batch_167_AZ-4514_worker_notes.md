# Batch 167, AZ-4514 worker notes (removal delay, mass-delete stop, account erasure)

Component 21 already had the copy engine (AZ-4513). This task adds the data server's removal keeper, the owners files the copy engine now writes (D23), two stored-form operations of 04, and the clearing of earlier enrolments' folders. Paths are relative to `src/components/21_data_server/` unless given in full.

## What was built, per AC

| AC | Built | Where |
|---|---|---|
| AC-1 | A copy whose file the replica no longer keeps starts waiting with `now` on the data server's own clock; removed once `first seen + delay` has passed, after one more lookup | `src/removal/mark.rs`, `src/removal/remove.rs` |
| AC-2 | A present copy loses its waiting (or kept) entry; due copies are looked up again before removal | `src/removal/mark.rs`, `src/removal/remove.rs` |
| AC-3 | Stop file when waiting user entries (not kept) first seen within the window and after the last release reach the threshold; derived files (`d` in the owners line) and erased accounts not counted; survives a restart; nothing removed while it exists except by erasure | `src/removal/keeper.rs` (`check_stop`), `src/removal/book.rs` |
| AC-4 | `RemovalKeeper::release()` (writes `released`, deletes the stop) and `keep_files()` (marks entries up to the stop as kept, deletes the stop); per data server | `src/removal/keeper.rs` |
| AC-5 | Lag port behind, replica statement or audit read failing, or no `blobs` row while copies are held: nothing marked, nothing removed, `held` | `src/removal/keeper.rs`, `src/removal/mark.rs` |
| AC-6 | Erasure before every hold: `deleting` row, or row gone and an `account_deleted` audit row (subject type `account`) naming it; all listed copies removed, waiting entries dropped, then the owners file removed once the row is gone | `src/removal/erase.rs` |
| AC-7 | Missing rows without the mark: ordinary gone copies (delayed, counted); an audit row naming a live, non-deleting account ignored | `src/removal/erase.rs` |
| AC-8 | `MainClockSkew::skew()` above `clock_limit` or unknown: removals wait, marking continues; `ReplicaLag::behind()`: everything but erasure waits | `src/removal/ports.rs`, `src/removal/keeper.rs` |
| AC-9 | `RemovalSettings::checked()` refuses a delay below `DELAY_FLOOR` (7 days) with `RemovalSettingsError::DelayBelowFloor`, text naming the floor | `src/removal/settings.rs` |
| D23 | `record_repo.rs` returns account and kind; the transfer appends `<blob id> <u|d>` to `<book>/<id>/owners/<account>` and syncs it before `offer` | `src/copy/record_repo.rs`, `src/copy/transfer.rs`, `src/removal/owners.rs` |
| Old enrolments | `clear_old_enrolments(current, roots)` removes `<root>/<other id>/` folders only | `src/removal/old_enrolments.rs` |
| 04 | `StoredBlobs::held_ids(after, limit)` and `remove_held(blob_id)` | `src/contracts/src/blobstore/stored.rs`, `src/components/04_blobstore/src/stored/held.rs`, `stored/mod.rs`, `stored/usage.rs` (`hex_folders` shared) |

## Tests

Real PostgreSQL 18 (`sc_testdb`) standing for the main database and the replica, real 04 volumes, copies made by the real copy engine (so the owners files are its own), manual clock, settable lag and skew doubles (`tests/removal/support.rs`, which reuses `tests/copy/support.rs` and `tests/copy/link.rs`). The threshold is 4 in tests (the default 200 scaled down; "199 and 200" is "3 and 4"); the defaults are asserted by value.

| AC | Test (`tests/removal/`) | Outcome |
|---|---|---|
| AC-1 | `delay::a_copy_is_removed_only_once_its_own_delay_passed_whatever_the_main_clock_says` | kept at 30 days minus 1 s with a 59-minute skew, removed at 30 days |
| AC-2 | `delay::a_waiting_copy_whose_file_is_back_stays_and_is_not_transferred_again` | kept after 31 days, no range fetched again; `gc_pending deleted` counts as present |
| AC-3 | `stop::the_stop_comes_at_the_threshold_only_without_derived_files_and_survives_a_restart` | no stop at 3 users + 3 derived, stop at 4, kept by a new keeper, nothing removed 31 days later |
| AC-3, AC-6 | `stop::an_account_is_erased_during_a_stop_which_stays_and_its_files_do_not_count` | erased files not counted; erasure during the stop; stop count unchanged |
| AC-4 | `stop::a_release_on_one_data_server_removes_its_due_copies_only` | released server removes its 4 due copies, keeps the one not due; the other stays stopped with all copies |
| AC-3 | `stop::keeping_the_files_of_a_stop_ends_it_and_keeps_them_for_good` | 4 kept, stop gone, nothing removed 31 days later |
| AC-5 | `holds::an_empty_partial_or_unreadable_view_marks_nothing_as_gone` | lag (partial or rebuilding), closed replica pool (failed), no rows (empty): held, nothing removed; a gone file is first seen only once the view is whole |
| AC-8 | `holds::clocks_apart_or_a_replica_behind_hold_removals_but_not_account_erasure` | 61 minutes and unknown skew hold; lag plus skew still erase an account; exactly 60 minutes removes |
| AC-6 | `erasure::a_marked_account_is_erased_in_the_next_step_online_and_after_a_reconnect` | `deleting` erased in the next step (owners file kept while the row exists); finished deletion seen after a day offline erased, owners file removed |
| AC-7 | `erasure::rows_missing_without_the_mark_are_delayed_and_counted_and_never_erased` | no erasure, counted to the stop; a forged audit row about a live account ignored |
| AC-9 | `extras::a_delay_of_six_days_is_refused_naming_the_floor`, `extras::the_defaults_are_thirty_days_two_hundred_files_a_day_and_an_hour_of_clock_difference` | refused with the floor; defaults by value |
| D23 | `extras::the_owners_line_is_on_disk_before_the_copy_is_offered` | each offer finds its line already on disk |
| Old enrolments | `extras::the_folders_of_earlier_enrolments_are_cleared_and_the_current_one_stays` | old id folders gone, current and foreign names stay |
| 04 | `src/components/04_blobstore/tests/stored/held.rs`: `held_ids_come_in_id_order_a_page_at_a_time_without_staged_parked_or_foreign_files`, `an_empty_volume_holds_no_ids_and_an_absent_root_is_an_error`, `a_removed_copy_is_gone_from_the_volume_and_removing_it_again_is_blob_missing` | |

## Points that differ from the brief, and why

- **Audit rows are read through `sc_audit::AuditReader::export`**, not by SQL in 21: `scripts/ci/check-audit-sql.sh` fails on any `audit_log` statement outside `src/shared/audit/src/repo.rs`. The export pages every `account_deleted` row since the epoch; it runs only when an account with an owners file has no row.
- **An owners file is removed only once the account row is gone.** While the row is `deleting`, each step removes the listed copies again (absent ones are no-ops), so a copy the engine installs while the purge is still running is erased too. `accounts_erased` counts an account that lost a copy or its owners file in the step.
- **Kind**: any `derived` row (thumb, preview, transcode) makes a file derived.
- **No fill-in from the replica for copies installed before this task** (D23 mentions it): nothing installed before AZ-4514 exists outside tests (the copy engine is not wired into the run loop yet). A copy without a line counts as a user file of unknown account.
- **`removal_step` errors**: a replica that cannot be read returns a held summary (AC-5), not `MainUnreachable`; only a local file or 04 failure is `Unexpected`.
- The book root is a new constructor argument of both `CopyEngine::new` and `RemovalKeeper::new`; the owners folder is `<book root>/<id>/owners` (D23 wrote `<state root>`).

## Notes for later tasks

- **AZ-4521 (run loop, commands)**: construct `CopyEngine` and `RemovalKeeper` with the same book root (on the data server's volume, outside 04's blob root); run `removal_step` at an interval well under 15 minutes (AC-27); do not run a removal step and a copy step at the same time; call `clear_old_enrolments(new_id, &[state_root, staging_root, book_root])` after a join; the operator commands call `release()` and `keep_files()`; type `RemovalSettings` in the configuration and refuse at start with `RemovalSettingsError` (AC-9). Implement `MainClockSkew` from what the link sees; `None` until it has seen the main server's clock holds removals.
- **AZ-4518 (replica lag)**: implement `ReplicaLag::behind()`; unknown must answer `true`.
- **AZ-4520 (status)**: `RemovalKeeper::stop()` gives the stop's start and count for `MassDeleteFreeze`; `RemovalStepSummary::held` says removals wait (stop, clock or lag). A clock hold is also `ClockSkew`.
- **AZ-4519 (dated database copies)**: removal timing is on the data server's own clock; a copy removed after the delay needs a dated database copy kept at least `delay` + 7 days (D12).
- The copy engine still copies files of an account in state `deleting` (the wanted list does not exclude them); the keeper erases them again each step until the account row is gone. Excluding `deleting` accounts from the wanted list (`copy/source_repo.rs`) would save the transfers.
