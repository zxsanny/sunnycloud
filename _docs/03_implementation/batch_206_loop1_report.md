# Batch Report

**Batch**: 206 (worktree session "desktop sync")
**Tasks**: AZ-3669_pipeline_desktop_local_to_server, AZ-3670_pipeline_desktop_server_to_local
**Date**: 2026-12-11
**Tracker**: In Testing after the run with the real server (2026-12-11)
**Last cumulative review**: batches 201 to 203

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3669, AZ-3670 | Done | `src/desktop/daemon`: `control`, `delete_guard`, `change_applier`, `feed_loop`, `pairs`, `pair_worker` | 4 new, 6 changed | 1 open, Low |

## Acceptance criteria

"Core" is our own logic against a fake server; "real" is the daemon's debug binary against the real server stack (API, database, proxy, identity provider of `tests/compose.test.yml`) in its own Docker project, 12 scenarios, all passed on 2026-12-11. See [the run](real_server_run_az3668-3670.md).

| AC | Core | Real | Evidence |
|----|------|------|----------|
| AZ-3669 AC-1 | Pass | Pass | `a_save_in_place_is_one_update_of_the_same_node_however_the_editor_does_it`, `size_picks_the_way_and_both_edits_go_on_their_base_revision` |
| AZ-3669 AC-2 | Pass | Pass | `the_gitignore_grammar_decides_what_is_excluded`, `new_rules_bring_in_what_the_old_ones_left_out_and_delete_nothing` |
| AZ-3669 AC-3 | Pass | Pass | `a_batch_of_199_local_deletes_is_released_without_a_hold`, `a_batch_of_200_local_deletes_is_held_and_none_is_released`, `confirmed_deletes_go_to_the_server_and_refused_ones_come_back` |
| AZ-3669 AC-4 | Pass | Pass | `changes_made_offline_are_sent_once_when_the_server_is_back`, `unfinished_work_continues_after_a_restart_without_a_hint`, `a_lost_answer_to_a_large_upload_makes_no_second_file` |
| AZ-3669 AC-5 | Pass | Pass on Linux; NOT-RUN on Windows | `files_that_are_only_in_a_cloud_are_listed_and_never_opened`, `a_locked_file_is_tried_again_at_growing_intervals_and_is_never_a_delete` |
| AZ-3669 AC-6 | Pass, by search | | see below |
| AZ-3670 AC-1 | Pass | Pass | `new_files_and_folders_come_and_nothing_is_sent_back` |
| AZ-3670 AC-2 | Pass | Pass | `a_remote_delete_goes_to_the_trash`, `a_moved_folder_keeps_its_files_and_their_nodes`, `an_edit_during_the_download_is_not_replaced`, `deletes_of_another_device_go_on_here_after_the_confirmation` |
| AZ-3670 AC-3 | Pass | Pass | `names_this_disk_cannot_hold_are_escaped_and_listed_and_never_sent_back`, `hostile_names_touch_nothing_but_their_own_file` |
| AZ-3670 AC-4 | Pass | Pass | `two_trees_become_one_and_only_what_the_server_does_not_have_is_sent` |
| AZ-3670 AC-5 | Pass | Pass | `after_a_restore_nothing_is_deleted`, `what_the_backup_does_not_have_is_sent_again_and_what_it_has_comes_back` |
| AZ-3670 AC-6 | Pass | Pass | `a_daemon_killed_between_two_pages_goes_on_where_it_was`, `a_stop_before_the_rename_leaves_the_old_file_and_is_made_up_for`, `a_download_cut_off_by_a_stop_is_never_a_delete_on_the_server` |
| AZ-3670 AC-7 | Pass, by search | | see below |

## Production callers (AZ-3669 AC-6, AZ-3670 AC-7)

| Operation | Caller |
|-----------|--------|
| one worker, watcher and applier per pair | `control/mod.rs` and `control/new_pair.rs` call `Pairs::start` |
| one feed loop per account | `runtime/account.rs` |
| `hash_file`, `upload` | `pair_worker/uploads.rs`, `first_sync/by_name.rs` |
| `stage_small`, `batch_commit` | `sync-core/src/small/` from `upload_small`, called by `pair_worker/uploads.rs` |
| `move_node`, `delete_node` | `pair_worker/moves.rs`, `pair_worker/deletes.rs` |
| checkpoints in the index | `pair_worker/uploads.rs` |
| the guard before every delete | `pair_worker/deletes.rs`, `change_applier/deletes.rs` |
| `poll_changes`, `head_cursor` | `feed_loop/mod.rs` |
| `list_children` | `change_applier/listing.rs`, `first_sync`, `pair_worker/changes.rs`, `pair_worker/deletes.rs` |
| `download`, `create_new_in`, `rename_over_in` | `change_applier/downloads.rs` |
| `trash` | `change_applier/deletes.rs` |
| the first-sync merger on a new pair and on a resync | `feed_loop/pairs.rs`, for every pair that owes a merge |

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_206_loop1_review.md](reviews/batch_206_loop1_review.md)

## Test Suite

- `sunnycloud-daemon`: 390 passed, 0 failed, 6 skipped. The two tests of a resolved hold ran 900 and 3500 times with 60 processes at once: no failure.
- fmt, clippy `-D warnings`: clean. Windows target: type check only.
- CI-parity on the whole workspace: deferred, at the latest before DONE.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The run with the real server waited for the machine | all "Real" columns | Run on 2026-12-11; two faults fixed, see the run report | clear |

## Commit

`[AZ-3669] [AZ-3670] A decision about held deletes is never lost`
