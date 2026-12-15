# Batch Report

**Batch**: 231
**Tasks**: AZ-4011_file_encryption_stream
**Date**: 2026-12-15
**Tracker**: AZ-4011 In Testing with this commit
**Last cumulative review**: batches 228-230 (`cumulative_review_batches_228-230_loop1_report.md`)

The vault core encrypts and decrypts files, one chunk at a time, so a 100 MiB file needs the memory of one chunk. Every
upload gets a new file key. A file opens only in its own vault and under the id the client expects, and it counts as
complete only after `finish`. The stored bytes are those of `vault_format.md` 2.1.0.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4011_file_encryption_stream | Done | `src/vault-core/src/file.rs`, `file/envelope.rs`, `file/tests*`, `secret.rs`, `constants.rs`, `error.rs`, `Cargo.toml` (`base64`, `poly1305`), `scripts/ci/layering.py` | 15 tests of files | The id a client expects comes from the encrypted file name, which AZ-4659 builds after decision D54 |

## AC Coverage

| AC | Test (`src/vault-core/src/file`) |
|----|------|
| AC-1 | `tests::files_of_every_edge_size_give_their_content_back`, `a_100_mib_file_gives_its_content_back_chunk_by_chunk` |
| AC-2 | `tamper::altered_streams_fail_at_the_first_wrong_chunk_and_never_finish`, `a_wrong_last_chunk_flag_is_refused`, `tests::a_file_that_stops_early_is_not_finished` |
| AC-3 | `tamper::a_thousand_revisions_of_one_file_open_only_with_their_own_envelope`, `tests::the_envelope_keeps_its_bytes_through_json` |
| AC-4 | `tamper::a_thousand_swaps_between_files_and_vaults_are_refused`, `tests::the_version_and_the_chunk_size_of_an_envelope_are_checked…` |
| AC-5 | `tests::a_file_above_the_callers_limit_is_refused`, `chunks_that_do_not_fit_the_declared_length…`, `a_100_mib_file…` |
| AC-6 | `tests::the_version_and_the_chunk_size_of_an_envelope_are_checked_when_it_is_read` |
| AC-7 | `tamper::a_thousand_swaps…`, `a_changed_envelope_does_not_open_the_file`; no name or folder goes into the encryption, so a rename, move, copy or restore changes nothing |

`known_file` compares an encrypted file byte for byte with one made outside the crate from the written format alone
(`spikes/AZ-4010_known_vault.py`). It matched on the first run. 18 deliberate breaks of
the code were each caught by a test.

## Code Review Verdict: PASS_WITH_WARNINGS

An independent agent read the code against the written format; both findings about key wiping were then confirmed in the
library sources.

| # | Severity | Category | Finding | Resolution |
|---|----------|----------|---------|------------|
| 1 | Medium | Spec-Gap | The format did not say how many chunks a file has, where the counter starts and what the flag byte holds | fixed in `vault_format.md`; no byte changed |
| 2 | Medium | Spec-Gap | The checks of an envelope and their order were not written down | fixed |
| 3 | Low | Security | The authentication part of the cipher left its one-time keys in memory: its `zeroize` feature was off | fixed: `poly1305` declared with it and pinned |
| 4 | Low | Security | `chacha20` 0.10.2 does not wipe the subkey it derives for a file | open, a limit of the library: recorded in `vault_core_api.md` (Open point 11); AZ-4017 searches for it |
| 5 | Low | Maint | Three tests accepted more than the one right outcome or could not fail | fixed: exact errors, distinct file keys |
| 6 | Low | Maint | No test for a chunk too long, a genuine extra chunk and a failing random source | fixed |
| 7 | Low | Maint | Older documents described the calls differently; the report of batch 230 named a renamed script | fixed |
| 8 | Low | Style | JSON reader hard to follow, two constants written twice | fixed |

## Test Suite

The complete local run of `ci_cd_pipeline.md` passed on 2026-12-15 with the changes of batches 231 and 232 together: the
static gates, lint, the vault crate natively (77 tests), in a browser engine (23 and 74 tests) and through UniFFI, licences,
4,315 workspace tests with the coverage gate (88.85%, every critical path above its minimum), and the server tests with the
features `vault` and `test-clock`.

Not true yet: that no key stays in memory. A search that works, written for AZ-4012 right after this batch, found the
file key and its cipher key (finding 4) on the stack after the file was finished. AZ-4012 fixes both. The search of batch
230 had missed the whole stack: it gave up on a memory region at its first page that was never used.

## Commit

`[AZ-4011] Vault: encrypt and decrypt files`
