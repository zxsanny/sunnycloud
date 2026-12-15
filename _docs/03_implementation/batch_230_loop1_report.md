# Batch Report

**Batch**: 230
**Tasks**: AZ-4009_vault_header_format, AZ-4010_vault_create_unlock
**Date**: 2026-12-15
**Tracker**: AZ-4009 and AZ-4010 In Testing with this commit
**Last cumulative review**: batches 228-230 (`cumulative_review_batches_228-230_loop1_report.md`)

The vault (encrypted folder, v1.2) can be made, opened with its passphrase or its recovery key, and given a new
passphrase. The stored bytes are frozen by the owner's answers D49 to D52 of 2026-12-15 (`vault_format.md` 2.0.0).

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4009_vault_header_format | Done | `src/vault-core/src/{header,kdf,secret,constants,error,lib}.rs`, `tests/header_bounds.rs`, `scripts/ci/layering.py` | header bounds, platform caps, structure, pin order | AC-3 in the WASM and phone builds is checked where the exports are made (AZ-4013, AZ-4014) |
| AZ-4010_vault_create_unlock | Done | `src/vault-core/src/{create,unlock,recovery,prepare,passphrase}.rs` and their tests, `Cargo.toml` (`icu_normalizer`, `blake2`) | create, open, recover, rewrap, tamper, fixed bytes | D53 open |

## AC Coverage

| AC | Test (`src/vault-core`) |
|----|------|
| AZ-4009 AC-1 | `header::tests::costs_outside_the_bounds…`, `…unknown_versions_and_wrong_lengths…`, `create::tests::refused_input_makes_no_vault…`, `tests/header_bounds.rs` (memory, time) |
| AZ-4009 AC-2 | `tests/header_bounds.rs` (real Argon2id at 64, 128 and 512 MiB) |
| AZ-4009 AC-3 | `header::tests::the_memory_cap_follows_the_platform`, `rewrap::a_change_refuses_costs…`; per build: AZ-4013, AZ-4014 |
| AZ-4009 AC-4 | `header::tests::unknown_versions_and_wrong_lengths…` |
| AZ-4010 AC-1 | `tamper::no_changed_byte_is_accepted_at_any_offset`, `tamper::swapped_wraps…` |
| AZ-4010 AC-2 | `tamper::a_key_that_the_header_does_not_commit_to…`, `tamper::a_vault_id_of_another_vault…` |
| AZ-4010 AC-3 | `rewrap::a_header_opens_only_at_or_above_the_pin` |
| AZ-4010 AC-4 | `rewrap::an_edited_generation_does_not_open`, `rewrap::a_change_needs_the_newest_genuine_header…` |
| AZ-4010 AC-5 | `rewrap::a_new_passphrase_replaces_the_old_one…` |
| AZ-4010 AC-6 | `recovery::tests` (4 tests), `create::tests::no_key_appears_in_the_header_or_in_debug_output` |
| AZ-4010 AC-7 | `tamper::weaker_costs_from_the_server_do_not_open` |
| AZ-4010 AC-8 | `create::tests::a_vault_opens_with_its_passphrase_and_its_recovery_key`, `prepare::tests` |

`create::tests::known_header` compares two headers byte for byte with ones made outside the crate, from the written
format alone (libsodium and a separate BLAKE3, `spikes/AZ-4010_known_vault.py` since batch 231). Both matched on the first run.
14 deliberate breaks of the code were each caught by a test.

## Code Review Verdict: PASS_WITH_WARNINGS

An independent agent read the code against the format; each finding was then checked in the sources.

| # | Severity | Category | Finding | Resolution |
|---|----------|----------|---------|------------|
| 1 | Medium | Security | The cipher crate kept a copy of each key on the stack: its `zeroize` feature was off | fixed: the feature is on. The contract already asked for wiping, so there was nothing to decide |
| 2 | Medium | Security | A returning device does not notice another vault's header when the passphrase is the same | open: owner decision D53 |
| 3 | Medium | Maint | No test fixed the bytes of the frozen format | fixed: `known_header` |
| 4 | Low | Security | Argon2's first hash left the passphrase in its buffer | fixed: `blake2` declared with `zeroize` |
| 5 | Low | Maint | The test that no key is printed could not fail for a key | fixed |
| 6 | Low | Maint | Cost bounds of a passphrase change and of a creation only partly tested | fixed |
| 7 | Low | Spec-Gap | Four places where the written format did not decide the result | fixed: Unicode version, place of `RecoveryKeyInvalid`, Argon2 inputs; `icu_normalizer_data` pinned |
| 8 | Low | Security | Two headers with the same counter look the same to a device | open: part of D53 |

## Test Suite

The complete local run of `ci_cd_pipeline.md` passed (2026-12-15): the static gates, lint, the vault crate natively, in a
browser engine (8 and 59 tests) and through UniFFI, licences, 4,298 workspace tests with the coverage gate, and the server
tests with the features `vault` and `test-clock`. In `src/web` one invisible character was written as an escape (cumulative
review C1): type check, lint and the 16 tests of the two files passed.

Not proven: that no key stays in memory. A scan of the process memory found none, but it also missed a key left there on
purpose, so the result means nothing. AZ-4012 AC-3 now asks for a scan with such a control.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | No task builds encrypted file names | 20 `description.md` section 10 | new task AZ-4659 | clear |
| 2 | A file of exactly 100 MiB is refused, because encryption adds 16 bytes per chunk | AC-14 | new task AZ-4660 | clear |
| 3 | Only the device that made a vault can find it: no server answer names the account's vault | AT-20-1 step 2 | new task AZ-4661 | clear |
| 4 | What a device remembers of a vault, and what a person does after a refusal | AZ-4010 AC-3; AT-20-1 step 4 | owner decision D53, before AZ-4013 and AZ-4014 | unclear |

## Commit

`[AZ-4009] [AZ-4010] Vault: create, open, recover, change passphrase`
