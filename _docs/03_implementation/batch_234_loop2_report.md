# Batch Report

**Batch**: 234
**Tasks**: AZ-4659_vault_encrypted_names
**Date**: 2026-12-16
**Tracker**: AZ-4659 In Testing with this commit
**Last cumulative review**: batches 231-233 (next after batch 236)

The server no longer sees the names of files and folders in a vault: every name becomes 216 characters of the same length.
This follows owner decision D54 (option A, 2026-12-16): a name has at most 104 bytes, about 52 Cyrillic letters.

## What changed

1. **`seal_name` and `open_name`** in the vault core. A file's name carries the file's id, so a client notices when the
   server swaps two files; a folder's name does not open as a file's.
2. **The server replaces a dot in a device label by `_`** when it names a conflict copy. A label such as `v1.2` looked like
   the start of a file extension when the copy was copied again, and the server then cut the name before it. For a plain
   name that is a cosmetic loss; an encrypted name would have been unreadable for good. This also changes ordinary copies: a
   device named `v1.2` now appears as `v1_2`.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4659_vault_encrypted_names | Done | `src/vault-core/src/{name,constants,error,file,lib}.rs`, `src/shared/names/src/conflict.rs`, `src/shared/clock/src/time.rs` | `src/vault-core/src/name/tests.rs` (6), `src/vault-core/tests/wiping.rs`, `src/shared/names/tests/conflict.rs` (1 new, 1 extended) | None |

## AC Coverage

| AC | Test |
|----|------|
| AC-1 | `name::tests::names_come_back_after_the_servers_name_rules` (9 names as a file's and as a folder's, each sealed twice; all 36 server keys differ), `known_names_are_byte_for_byte_those_of_the_written_format` (made outside the crate by `spikes/AZ-4659_known_names.py`) |
| AC-2 | `name::tests::copies_of_copies_made_by_the_server_stay_readable` (6 labels, up to 998 names taken, 5 copies deep), `sc_names` `the_first_216_bytes_of_a_name_without_a_dot_survive_copies_of_copies` |
| AC-3 | `name::tests::altered_foreign_and_plain_names_are_refused` (each of the 216 characters changed), `sealed_content_that_breaks_the_layout_is_refused` |
| AC-4 | `name::tests::a_name_above_the_limit_or_without_random_bytes_is_not_sealed` |

**Deliberate breaks:** 2. Keeping the dot in a label fails both copy tests; removing the memory wipe from the two new
operations fails `wiping.rs` in both builds.

## Code Review Verdict: PASS

`reviews/batch_234_loop2_review.md`

## Test Suite

The same checks as CI runs, on this branch (`scripts/ci`), all green:

- Whole workspace with coverage thresholds: 4,322 tests run, 4,322 passed, 68 marked `#[ignore]` in the code and not run.
- `vault-core` natively, in V8 (WASM), through its Kotlin bindings, and its licence list; the `mobile-core` bindings.
- Lint, formatting, layering, dependency pinning, licences, the SQL and database gates, the dependency audit, and the server's
  tests with the features `vault` and `test-clock`.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The server checks names for `/`, control characters and the like, and cannot do so for a name it cannot read | none | The client checks before it seals: added to `vault_core_api.md`, AZ-3954 (AC-12) and AZ-4026 (AC-8) | clear (`sc_names.md`, `validate_name` is the one set of rules) |
| 2 | What a client shows for an entry whose name does not open | none | Listed as unreadable, the other entries still show: added to AZ-3954 (AC-12) and AZ-4026 (AC-8) | clear (AC-60: altered data is refused, never shown as good) |
| 3 | What a device stores for D53, when, and what a person can do after a refusal | AZ-4659 flagged concern | Added to AZ-3954 (AC-13) and AZ-4026 (AC-9) | clear (D53, option A) |

## Commit

`[AZ-4659] Vault: names of files and folders are encrypted`

## Next Batch: AZ-4013_vault_wasm_adapter, AZ-4014_vault_uniffi_adapter
