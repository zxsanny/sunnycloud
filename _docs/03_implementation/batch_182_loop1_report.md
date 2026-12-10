# Batch Report

**Batch**: 182
**Tasks**: AZ-3918_hostile_names_escape
**Date**: 2026-12-10
**Tracker**: AZ-3918 → In Testing (read back after the commit)
**Last cumulative review**: batches 180-182 (this commit); next: batches 183-185

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3918_hostile_names_escape | Done; legs with the real server or the whole daemon NOT-RUN | `src/desktop/daemon`: `change_applier` (new `names.rs`: escaping on apply), `pair_worker` (the server's name on every upload and move, no retry of a refused name, no delete after a rename to a forbidden name), `local_changes` (new `rejected.rs`: the live list), `local_index` (`server_name`, `escaped_entries`, state `name_escaped` removed), `platform_fs` (`name_profile`) | 10 new | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Partial | `hostile_names_touch_nothing_but_their_own_file` on the real disks of Linux and Windows (ext4/NTFS): the 17 accepted names of DS-12 plus a 255-byte one, 6 traversal and control names, canary files inside and outside the root. Links and junctions are listed since AZ-3907. The names come from a fake server; with the real one (IT-14-14): NOT-RUN, handover in AZ-3669 |
| AC-2 | Pass (daemon side) | `names_this_disk_cannot_hold_are_escaped_and_listed_and_never_sent_back`. The method `list_escaped` itself is AZ-3917, which reads `escaped_entries` |
| AC-3 | Pass | `an_escaped_name_never_takes_the_place_of_another_file` in both orders, and on the real Windows disk in the test of AC-1 |
| AC-4 | Pass | `an_edit_and_a_move_keep_the_name_on_the_server_and_a_rename_gives_a_new_one`, `a_delete_taken_back_brings_the_name_of_the_server_back` |
| AC-5 | Partial | `names_no_server_accepts_are_listed_until_they_are_renamed`, `a_refused_name_is_not_tried_again_until_the_file_changes`, `a_name_the_server_does_not_accept_deletes_nothing_there`. The daemon knows the rule itself, so there are 0 attempts, not 1. How the list reaches the settings window is D30; the 10-minute run FT-N-51 with the whole daemon: NOT-RUN, AZ-3669 |

## Discovered during implementation

| What | Spec ref | Handling | Clear? |
|------|----------|----------|--------|
| A synced file renamed to a forbidden name was deleted on the server (to its trash) while it was still on the computer. Found by the independent check for D30 | AC-5 | Fixed, D29 in `az-3918-hostile-names/decisions.md`, safe to accept unread | clear |
| The interface to the settings window has no place for files that cannot be synced | AC-5, `ipc_schema.md` open point 2 | D30, waiting for the operator; blocks only that part of AZ-3917 and AZ-3900 | open |
| State `name_escaped` cannot say whether the file is also synced or dirty | Outcome | Removed (it was never used); `escaped_from` is the marker; documents aligned | clear |
| A real file of the server whose name an escaped one has would wait for ever | AC-3 | The escaped one takes the next free name | clear |

## Code Review Verdict: PASS

Reviewed inline over the whole diff. Findings, all fixed: a held delete that the user takes back used the name on disk as the name on the server (`change_applier/holds.rs`); the listing of a folder was written out in seven places (`PlatformFs::walk_folder`). The cumulative review of batches 180-182 is in the same commit.

## Test Suite

CI-parity: PASS. Linux: `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `audit.sh`, `rust-lint.sh`, `check-coverage.sh` (4,063 tests), the `vault`, `test-clock` and `test_hold` legs, all on the committed source. The Kotlin bindings are not touched. Windows, on the same source: daemon clippy clean, whole daemon suite green (185 unit, 19 integration).

## Commit

`[AZ-3918] Hostile names: escape on apply, no retry, no delete`

## Next: AZ-3915 (tray, autostart); AZ-3906 waits for D25
