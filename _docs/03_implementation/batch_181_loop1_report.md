# Batch Report

**Batch**: 181
**Tasks**: AZ-3907_placeholders_locks_hash_budget
**Date**: 2026-12-10
**Tracker**: AZ-3907 → In Testing (read back after the commit)
**Last cumulative review**: batches 177-179; next: batches 180-182

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3907_placeholders_locks_hash_budget | Done; whole-daemon legs NOT-RUN | `src/desktop/daemon`: `platform_fs` (kinds `Placeholder` and `Junction`, cloud root check, busy reads), `local_changes` (skipped list), `pair_worker` (lock retries, evicted files), new `thread_priority`; `src/shared/config` (two keys) | 7 new on Linux, 3 new on Windows | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Pass | `files_that_are_only_in_a_cloud_are_listed_and_never_opened`, `a_file_that_is_only_in_a_cloud_is_neither_read_nor_deleted`, `the_list_of_skipped_files_follows_the_disk_between_rescans` |
| AC-2 | Partial | `a_file_that_is_only_in_the_cloud_is_recognised_and_stays_there` on real Cloud Files placeholders: listed, refused, still not on the disk afterwards. The whole daemon over 500 files (IT-14-9): NOT-RUN, AZ-3669 AC-5 |
| AC-3 | Partial | `PlatformFs::is_cloud_managed`, checked on Windows in the same test. `add_pair`, which answers `CloudManagedRoot`, is AZ-3917; the call is in its handover |
| AC-4 | Pass | `what_is_not_a_file_or_folder_is_listed_with_its_reason`, `a_hard_link_is_a_file_of_its_own`; the kinds on real disks in the file layer tests of Linux and Windows |
| AC-5 | Pass | `a_locked_file_is_tried_again_at_growing_intervals_and_is_never_a_delete` |
| AC-6 | NOT-RUN | Needs the whole daemon: AZ-3669 AC-5. A partly locked file reads as busy on Windows: `a_file_locked_by_a_program_that_shares_it_reads_as_busy` |
| AC-7 | NOT-RUN | Needs the whole daemon (PT-14-2), in the handover of AZ-3669. The share is tested in sync-core (`hash_guards.rs`); `thread_priority::lower` has no caller until AZ-3669 starts the runtime |

## Discovered during implementation

| What | Spec ref | Handling | Clear? |
|------|----------|----------|--------|
| How "user active" is detected, which markers tell a cloud-managed folder, and what "low priority" belongs to | flagged concerns, AC-7 | D26, D27, D28 in `az-3907-placeholders-locks/decisions.md`, all safe to accept unread | clear |
| `desktop.hash_cpu_share` would repeat `sync_hash_cpu_share` | Outcome | One key; documents aligned | clear |
| A placeholder can be a folder, whose content cannot be listed without its cloud | AC-1 | Its known files keep their state and are never taken for deleted (`what_is_in_a_folder_that_is_only_in_a_cloud_is_not_gone`) | clear |
| On a Windows disk with a cloud client's filter, a rename that changes only the case of a name failed for ever. Found because the new cloud test switched the filter on | AZ-3905 | Fixed in `platform_fs/windows/nt.rs` (no POSIX flag on a rename that keeps), test `a_name_can_change_only_its_case_on_a_disk_with_a_cloud_folder`, gotcha `windows-cloud-filter-breaks-case-renames.md` | clear |

## Code Review Verdict: PASS

Reviewed inline over the whole diff. No open finding.

## Test Suite

CI-parity: PASS. Linux: `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `audit.sh`, `rust-lint.sh`, `check-coverage.sh` (4,053 tests), the `vault`, `test-clock` and `test_hold` legs; the rename fix came after it and is Windows-only code, so lint and pinning were repeated. The Kotlin bindings are not touched. Windows: daemon clippy clean, whole daemon suite green (175 unit, 19 integration).

## Commit

`[AZ-3907] Cloud placeholders, locked files, hashing budget`

## Next: AZ-3915 (tray, autostart), AZ-3918 (hostile names); AZ-3906 waits for D25
