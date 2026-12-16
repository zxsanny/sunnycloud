# Batch Report

**Batch**: 234
**Tasks**: AZ-4665_user_sharing_contract, AZ-4666_sharing_user_shares, AZ-4667_tree_shared_scope, AZ-4669_identity_people_lookup
**Date**: 2026-12-16
**Tracker**: AZ-4665, AZ-4666, AZ-4667 and AZ-4669 In Testing with this commit
**Last cumulative review**: batches 231-233; the next one is due after batch 236

The server can store that a user may view or edit a file or folder of another user, and the file tree keeps that user inside
it. Nothing of this can be used yet: the routes (AZ-4671, AZ-4672), the wiring (AZ-4675) and the pages come next.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4665_user_sharing_contract | Done | ADR-020, `contracts/06_sharing/user_shares.md`, AC-84 to AC-89, `src/contracts/src/{sharing/users,tree/shared,identity/people}.rs` | document check | None |
| AZ-4666_sharing_user_shares | Done | `src/migrations/20261216100000_create_share_members_table.*`, `06_sharing/src/{members,member_repo,lifecycle}.rs` | 7 on PostgreSQL | None |
| AZ-4667_tree_shared_scope | Done | `02_tree/src/{shared,shared_repo,service,reader,reader_repo}.rs`, `20_vault_service/src/service.rs` (one lock), `scripts/ci/check-db-gates.sh` (gate 6) | 9 on PostgreSQL, 1 in 20 | Review finding 1, fixed |
| AZ-4669_identity_people_lookup | Done | `01_identity/src/{people,account_repo}.rs` | 2 on PostgreSQL | None |

## AC Coverage

| AC | Test |
|----|------|
| AZ-4665 AC-1 | the rules of `design.md` sections 3 and 4 compared with AC-84 to AC-89 |
| AZ-4666 AC-1 | `user_shares::a_second_grant_changes_the_role_of_the_one_share_and_each_step_is_audited` |
| AZ-4666 AC-2 | `user_shares::targets_and_people_that_cannot_be_shared_are_refused_and_write_nothing` |
| AZ-4666 AC-3, AC-4 | `user_shares::only_the_member_opens_a_share_and_nobody_after_it_ended` |
| AZ-4666 AC-5 | `user_share_rules::an_end_waits_for_the_write_that_holds_the_share_and_a_later_write_is_refused` |
| AZ-4666 AC-6 | `user_share_rules::erasing_an_account_removes_the_shares_it_gave_and_received_only` |
| AZ-4667 AC-1 | `shared_scope::everything_outside_the_shared_folder_answers_as_a_random_id_and_nothing_changes` |
| AZ-4667 AC-2 | `shared_scope::a_viewer_changes_nothing_and_learns_nothing_from_the_refusal` |
| AZ-4667 AC-3 | `shared_scope::the_shared_folder_itself_is_not_renamed_moved_or_deleted` |
| AZ-4667 AC-4 | `shared_scope::everything_outside_…`, `shared_scope::a_change_that_waited_for_the_owners_move_out_of_the_share_is_refused` |
| AZ-4667 AC-5 | `shared_scope::a_member_reads_the_shared_folder_…_without_the_vault`, `a_folder_that_holds_a_vault_is_neither_deleted_nor_moved_by_a_member`; `service_root_race::a_member_deleting_the_folder_above_…` (20) |
| AZ-4667 AC-6 | `shared_scope::a_scope_opened_before_the_share_ended_or_changed_writes_nothing` |
| AZ-4667 AC-7 | `shared_scope::a_deleted_shared_folder_or_a_deleted_folder_above_it_ends_the_reach` |
| AZ-4669 AC-1, AC-2 | `people::active_users_are_found_by_a_part_of_their_name_in_any_case_without_the_caller`, `people::at_most_twenty_are_found_and_ids_are_described_in_any_state` |

**Deliberate breaks:** 5, each found by a test: without the owner's lock on a change, without the check of the new parent,
without the vault rule, with a guard that always agrees, and without the lock when a vault is created.

## Code Review Verdict: PASS

`reviews/batch_234_loop1_review.md`: one High finding (a vault made during a member's delete), fixed with a test.

## Test Suite

The local run of `ci_cd_pipeline.md` passed on 2026-12-16: lint, the migrations applied, reverted and applied again on an
empty database, the static gates, their own tests, 4,334 workspace tests with the coverage gate (88.48%, every critical path
above its minimum), and the server tests with the features `vault` and `test-clock`. The first run of the gate against
`now()` found it in the new test of component 20; the test was corrected before the workspace tests were built, and the gate
ran again. The web app did not change, so its checks did not run.

## Commit

`[AZ-4666] [AZ-4667] Sharing with users: table, access check, lookup`
