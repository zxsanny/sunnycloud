# Cumulative Review — batches 164 to 166 (loop 1)

**Date**: 2026-12-06
**Range**: `bb72bd0^..6e673bd` (batch 164 key delivery AZ-4540 with the 04 keyring v2 seal, batch 165 enrolment and tokens AZ-4511, batch 166 copy engine AZ-4513)
**Verdict**: PASS_WITH_WARNINGS (after fixes)

An independent read-only agent read the three batches together, following the data server's contracts across them: the key bundle and its confirmation, the token and its rotation, the copy step and its space rules. It found no Critical or High problem, 5 Medium and 6 Low. Eight were fixed in component 21 with a test each. Three only change what later tasks must do and went into their specs.

## Findings

| # | Sev | Category | Location | Finding | Outcome |
|---|---|---|---|---|---|
| 1 | Medium | Bug | `receiver/mod.rs`, `receiver/state.rs` | After a revoke or a restore the data server enrols under a new id whose bundles start at version 1, but its state folder still held the old version, so every bundle was refused as older | **Fixed**: the state lives in `<state root>/<data server id>/`. Test `after_a_new_enrolment_the_first_bundle_is_accepted_although_an_older_id_held_a_higher_version` |
| 2 | Medium | Bug | `credentials.rs`, `enrolment/auth.rs` | Two concurrent requests could mint two rotated tokens; the data server kept the first, which the main server no longer knew, and after a restart it held only a refused token | **Fixed**: the data server keeps the previous token until a request with the current one is accepted (`keep_rotated`, `rotation_accepted`; `enrolment()` returns both). Tests `a_rotated_token_keeps_the_previous_one_across_a_restart_until_the_new_one_is_accepted`, `a_token_minted_twice_does_not_lock_the_data_server_out_after_a_restart` |
| 3 | Medium | Spec-Gap | AZ-4516 | No spec said how the rotated token and `password_live` reach the data server | **Spec note**: a `Sunnycloud-Rotated-Token` response header on every data server route, `Confirmed { password_live }` as the confirm body (AZ-4516, AZ-4521) |
| 4 | Medium | Perf | `copy/walk.rs` | Once the copy was complete, every step walked the whole wanted list | **Fixed**: `CopySettings::scan_budget` (default 10,000 listed files per step); the step stops and keeps its cursor. Test `a_step_stops_after_its_scan_budget_and_the_next_one_continues_from_there` |
| 5 | Medium | Bug | `copy/transfer.rs` | Holder failures and cut ranges were dropped without a log, and a step where every holder failed reported success | **Fixed**: logged with ids only; a step where every file failed at every holder with an unexpected error returns `Unexpected`. Test `a_holder_failing_unexpectedly_for_every_file_makes_the_step_an_error_and_counts_nothing` |
| 6 | Low | Bug | `delivery/mod.rs`, `delivery/key_repo.rs` | A late confirmation of an older version could lower the live version and put the older password back on the replication login | **Fixed**: confirmations run one at a time (one API process, ADR-002); the verifier is applied only above the live version; the statement never lowers the live or confirmed version. Tests `interleaved_confirmations_never_put_an_older_password_back`, `a_late_confirmation_of_an_older_version_lowers_nothing_and_applies_nothing` |
| 7 | Low | Bug | `delivery/key_repo.rs` | The rotation gate counted data servers enrolled before a restore, which can never confirm again | **Fixed**: they are left out; `MainKeyDelivery::new` takes the epoch port. Test `after_a_restore_a_server_enrolled_before_it_no_longer_holds_the_gate` |
| 8 | Low | Spec-Gap | AZ-4518 | Bundle extra format 1 carries one certificate fingerprint; a certificate change needs two | **Spec note** in AZ-4518: format 2 with a list, fingerprints from a provider port at seal time, per-version tracking |
| 9 | Low | Perf | `enrolment/repo.rs` | Every data server request took a row lock | **Fixed**: a plain read; conditional `UPDATE`s only to mint, promote or move a stale contact; a lost race reads again. Tests `a_plain_contact_within_thirty_seconds_neither_writes_nor_locks_the_row`, `two_concurrent_requests_during_a_rotation_are_both_accepted_and_a_handed_out_token_works` |
| 10 | Low | Spec-Gap | AZ-4514 | Copies parked for the removal delay are not counted as held space | **Spec note** in AZ-4514: they stay in `held_bytes`; old ids' state and staging folders are cleared there too |
| 11 | Low | Bug | `copy/walk.rs` | The resume cursor passed over a file 04 refused for space, or one no holder delivered, until the list wrapped | **Fixed**: the cursor stops before the first such file, which the next step tries first; a file that fails again on that retry is passed over so it cannot pin the walk. Test `a_file_04_refuses_for_space_is_the_first_one_tried_in_the_next_step_after_room_is_made` |

The fix worker checked each finding against the code before changing it; all eight held. Details: `cumulative_review_164-166_fix_worker_notes.md`.

## Verification

- `cargo clippy --locked -p sunnycloud-data-server --all-targets -- -D warnings`: clean.
- `cargo test --locked -p sunnycloud-data-server --no-fail-fast`: 71 passed.
- `layering.py src`: 19 rules hold. `check-db-gates.sh`: 5 of 5.
- CI parity: lint, quick gates, script tests, audit, layering, coverage gate, and the vault, clock and hold legs (581 passed, 0 failed) all green.

## Carried forward

- AZ-4521 wiring changed: `MainKeyDelivery::new` gains `epoch`, `KeyBundleReceiver::new` takes the state root, `scan_budget` goes into config, the run loop stores and drops rotated tokens (spec note written).
- AZ-4514's design question (how a data server knows a removed file's account and kind) was settled as D23 with a second opinion; the design is in the AZ-4514 spec.
- AZ-4518 to AZ-4521 stay blocked on owner need N8.
