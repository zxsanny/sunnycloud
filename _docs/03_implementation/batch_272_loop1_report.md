# Batch Report

**Batch**: 272 (loop 1, `dev`)
**Tasks**: AZ-4711_shared_vault_reach
**Date**: 2026-12-19
**Tracker**: AZ-4711 → In Testing (read back after the commit)
**Last cumulative review**: `cumulative_review_batches_268-270_loop1_report.md` (batches 271 and 272 since)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4711_shared_vault_reach | Done | 13 source, 1 contract, 2 contract docs | 4 new tree, 1 new sharing, 1 new vault, 1 new transfer; 4 components 584/584 | None open |

What changed (ADR-021):
- 02: the reach closes at a node whose `vault_id` differs from the share's vault, which is the top's vault only when the
  top is a vault root (its parent is outside every vault). A top inside a vault reaches nothing. Listings, the folder
  watch, `SAVEABLE` and `LIVE_TOPS` follow the same rule; `VAULT_BELOW` ignores the node's own vault, so an editor deletes
  and moves inside the shared vault.
- 02: a member sees `client_meta` of a vault file (the wrapped file key) and a member's save of a vault file stores it;
  ordinary files keep hiding the owner's device data.
- 06: the vault root may be shared; a node inside a vault is still `TargetNotShareable`. New contract `NodeShares`,
  answered by `PgShareGuard`.
- 20: `create_vault` refuses a shared folder with `VaultExists` (409 `vault_exists`), after 02 locked the folder.
- 03: a member's save over a file of the share uses that file's vault flag for the start-time size limit.

AC coverage:

| Check | Test |
|-------|------|
| 1 vault root shared, inside refused | `06 user_shares::the_vault_root_is_shared_with_its_role_while_a_folder_inside_the_vault_is_refused`, `targets_and_people_that_cannot_be_shared_are_refused_and_write_nothing` |
| 2 member lists and reads with `client_meta`; others do not reach | `02 shared_vault::a_member_of_the_shared_vault_reads_its_files_with_their_keys_and_nothing_outside_it`; `shared_scope::everything_outside_the_shared_folder_answers_as_a_random_id_and_nothing_changes` |
| 3 view cannot write; edit creates, renames, moves, deletes; no boundary move | `02 shared_vault::a_viewer_of_the_shared_vault_changes_nothing`, `an_editor_of_the_shared_vault_changes_it_inside_and_cannot_take_a_file_out` |
| 4 vault upload over the limit through the share refused | `03 shared_vault::an_editor_of_a_shared_vault_is_held_to_the_vault_limit_and_keeps_the_file_key` |
| 5 "Shared with me" lists a shared vault root | `02 shared_vault::a_member_of_the_shared_vault_reads_...` (`live_tops`) |
| 6 a shared folder cannot become a vault root | `20 service_root::a_shared_empty_folder_is_vault_exists_until_its_share_ends` |
| defence | `02 shared_vault::a_share_of_a_node_inside_a_vault_reaches_nothing` |

## Code Review Verdict: PASS_WITH_WARNINGS

Two nits: an unformatted import (fixed by rustfmt); vault creation on a shared folder answers the generic
`vault_exists` (skipped here, the web dialog names the three causes: added to AZ-4713).

## Test Suite

CI-parity gate on `dev`: rust-lint (fmt, clippy legs, database step) PASS; supply-chain checks PASS; OpenAPI drift none;
`sunnycloud-server --features vault|test-clock --tests` PASS; workspace nextest 4568/4576 with `-j 8`, the 8 failures
(sync-feed, too many database connections) PASS when re-run with `-j 2`.

## Discovered during implementation

| Spec ref | What | Proposed handling | Clarity |
|----------|------|-------------------|---------|
| AZ-4711 outcome (02), "a move across the vault boundary stays 409 `vault_boundary`" | For a member the target outside the vault is outside the share's reach, so the answer is `NotFound` (404), not 409. The owner still gets 409. | Keep: a member must not learn about folders outside the share. | clear |
| AZ-4711 outcome (02), "lists and downloads its files (with `client_meta`)" | A member's save dropped `client_meta`, which would have lost the file key of every vault file a member uploads. | Fixed in this batch (`publish_repo::insert_revision` keeps it for vault files). | clear |
| Check 6 | Vault creation on a shared folder reuses 409 `vault_exists`. | The web explains it (AZ-4713). | clear |
