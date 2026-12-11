# Batch Report

**Batch**: 201 (worktree session "desktop sync"; numbers from 201 on, so they never meet those of the main session)
**Tasks**: D30 in the contracts and `ipc_schema`; AZ-3906_first_sync_merger
**Date**: 2026-12-11
**Tracker**: AZ-3906 → In Testing (read back)
**Last cumulative review**: none yet in this worktree; due after batch 203

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| D30 (part of AZ-3917 and AZ-3900) | Done: contracts 1.1.0, types, method table, stub daemon, typed client | `src/desktop/ipc_schema`, `src/desktop/settings` | 1 new | None |
| AZ-3906_first_sync_merger | Done; legs with the real server NOT-RUN | `src/desktop/daemon`: new `first_sync`, `local_index` (`merge_owed`, `merge.rs`), gates in `pair_worker` and `change_applier`, `change_applier/listing.rs` | 20 new | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Pass (fake server) | `two_trees_become_one_and_only_what_the_server_does_not_have_is_sent`. DS-13 with the real server (IT-14-11): NOT-RUN, AZ-3669 |
| AC-2 | Pass | `the_server_version_takes_the_place_only_after_the_local_one_is_sent` |
| AC-3 | Pass | `a_merge_that_is_stopped_goes_on_where_it_was`: stopped in the listing, while hashing and between every later step |
| AC-4 | Pass | `assert_merged`, `what_the_backup_does_not_have_is_sent_again_and_what_it_has_comes_back` |
| AC-5 | Pass | `files_whose_names_differ_only_in_case_are_both_kept` |
| AC-6 | Pass | `first_sync/tests/restored.rs`, all five |
| AC-7 | Pass | `first_sync/tests/away.rs`, all seven |

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_201_loop1_review.md](reviews/batch_201_loop1_review.md)

## Test Suite

- Desktop crates (`sunnycloud-daemon`, `ipc_schema`, `sunnycloud-settings`): 392 passed, 0 failed, 6 skipped (they need another system or an isolated child). `first_sync` line coverage 94.7 to 100 %.
- fmt and clippy `-D warnings` on the desktop crates: clean.
- CI-parity on the whole workspace: deferred. The main session ran phone tests on this machine (runtime lock held), and full checks next to them fail both. It runs when the machine is free, at the latest before DONE; its result is in the report of that batch.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | After a restore a clean file can be newer than the backup. The server then shows another revision, and a plain update would replace the only copy of the newer content | AC-6, NFT-RES-07 | The merge asks the server whether it knows the local revision; if not, the file is kept as a conflict copy | clear (0 files lost) |
| 2 | The folder of a pair itself was made after the backup | none | The listing answers `NotFound`, the pair keeps owing its merge and nothing is lost, but it never syncs until the user connects it again. The status view should say so: AZ-3917 | clear |
| 3 | The user confirms held deletes while the pair still owes a merge | AC-29 | The delete is found again by the rescan after the merge and is held again, so the user is asked twice. Nothing is deleted by mistake | clear |

## Commit

`[AZ-3906] First sync: compare the pair with the whole server folder`

## Next Batch: AZ-3904
