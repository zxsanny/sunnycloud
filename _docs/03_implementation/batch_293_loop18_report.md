# Batch Report

**Batch**: 293 (loop 18, batches 1 to 5 of the plan together: each needs the one before it to be useful)
**Tasks**: AZ-4746_files_that_moved_out, AZ-4747_moved_copies_are_kept, AZ-4748_reading_connection, AZ-4749_moved_files_open, AZ-4750_files_leave_a_full_disk, AZ-4751_shared_space_counts_lent_disks, AZ-4752_shared_space_on_the_pages
**Date**: 2026-12-22
**Tracker**: AZ-4746 to AZ-4752 → In Testing

## Task Results

| Task | Status | Tests |
|------|--------|-------|
| AZ-4746 | Done: a mark says that a file left; nothing takes it for lost | `stored/moved.rs` |
| AZ-4747 | Done: files with fewer than two good copies come back; a removed computer gives back first | `lent/moved.rs`, `lent/last_copies.rs` |
| AZ-4748 | Done: one outgoing connection per computer, read in ranges | `lent/reading.rs`, `reading/tests.rs`, `it/storagemachine` |
| AZ-4749 | Done: moved files open, chunk by chunk verified, the other computer takes over | `stored/lent.rs` |
| AZ-4750 | Done: below 15 % free the largest old files leave, up to 20 % | `lent/leave.rs` |
| AZ-4751 | Done: lent disks add to the shared space | `lent/leave.rs`, `pool.rs` |
| AZ-4752 | Done: pages, texts, live rows, guide, ADR-019 and ADR-023, AC-2, AC-39, AC-43, AC-73, AC-74 | web |

## Code Review Verdict: PASS after fixes

`reviews/batch_293_loop18_review.md`: an independent reviewer found one critical and two high defects, all fixed with tests.
