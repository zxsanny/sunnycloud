# Batch Report

**Batch**: 203 (worktree session "desktop sync")
**Tasks**: AZ-3917_daemon_control_impl
**Date**: 2026-12-11
**Tracker**: AZ-3917 → In Testing (read back)
**Last cumulative review**: due now, batches 201 to 203

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3917_daemon_control_impl | Done; legs with the real server NOT-RUN | `src/desktop/daemon`: new `control` and `pairs`; small changes in `local_index`, `delete_guard`, `auth`, `pair_worker`, `feed_loop`, `platform_fs`, `tray`. `ipc_schema`: the error for a setting that does not decode. `sync-core`: `set_pace` (own commit) | 36 new | 2 open, Low |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Pass (fake server) | `every_unusable_address_has_its_own_error_and_the_old_one_stays`, `the_address_cannot_change_while_signed_in` |
| AC-2 | Pass (fake server) | `only_folders_are_listed_page_by_page`, `without_a_sign_in_there_are_no_folders_and_no_pairs` |
| AC-3 | Pass (real disk, fake server) | `every_fault_of_a_new_pair_has_its_own_error` (14 cases), `a_folder_of_another_cloud_is_refused`, `a_missing_path_is_made_on_the_server_and_the_probe_is_stored` |
| AC-4 | Pass | `an_unknown_pair_is_unknown_to_every_method_and_a_hold_has_to_be_there` |
| AC-5 | Pass; the cap on a real transfer is a test of sync-core | `control/tests/settings.rs`, `a_value_no_setting_can_have_names_its_key`, `a_rate_holds_back_the_next_block_until_it_is_lifted` |
| AC-6 | Pass | `control/tests/events.rs` |
| AC-7 | Pass (fake server) | `a_login_needs_an_address`, `a_logout_without_the_server_deletes_the_token_here_and_says_so`; no token in any answer: `token_never_on_the_wire` |
| AC-8 | NOT-RUN | a performance budget, waived (`gap-decisions.md` row 38) |
| AC-9 | Pass | `control/tests/lists.rs`, `what_changes_without_a_call_is_told_in_few_events` |

IT-14-15 with the real server: NOT-RUN, with the pipelines AZ-3668 to AZ-3670.

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_203_loop1_review.md](reviews/batch_203_loop1_review.md)

## Test Suite

- `sunnycloud-daemon`, `ipc_schema`, `sunnycloud-settings`: 443 passed, 0 failed, 6 skipped. The tests of `control` ran 15 times in a row without a failure.
- Line coverage: `control` 75 to 94 %, `pairs/mod.rs` 94 %, `pairs/client.rs` 64 % (one line per call that only passes it on).
- fmt and clippy `-D warnings`: clean.
- CI-parity on the whole workspace: deferred, the machine is busy with the phone tests of the main session. At the latest before DONE.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | Nothing enforced the bandwidth limit | Flagged concern | `HttpSyncClient::set_pace`, kept where file content moves | clear |
| 2 | The task leaves "spawning the parts" out, but `add_pair`, `pause`, `resolve_hold` and new rules have to reach them | Excluded | `pairs` starts and stops the parts of one pair; what starts all of them stays in AZ-3668 | clear |
| 3 | A pair whose server folder is gone | `first_sync` | Open in the spec; a way to show it changes the interface | unclear, owner |

## Commit

`[AZ-3917] What the settings window and the tray can ask for`

## Next Batch: AZ-3668
