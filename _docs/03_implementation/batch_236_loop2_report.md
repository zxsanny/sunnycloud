# Batch Report

**Batch**: 236
**Tasks**: AZ-4662_vault_refuses_plain_entries, AZ-4015_vault_vectors_ci_gate, AZ-4016_vault_fuzz_targets, AZ-4017_vault_perf_security_tests
**Date**: 2026-12-16
**Tracker**: the four tasks In Testing with this commit
**Last cumulative review**: batches 231-233 (batches 234-236 are reviewed next, `cumulative_review_batches_234-236_loop2_report.md`)

The server no longer takes a readable file, folder or name into a vault, so an app that knows nothing of vaults cannot put
one there by mistake. The vault format now has a second, independent implementation that every build is compared with, and
20,000 damaged inputs are tried on every run.

## What changed

1. **The server refuses readable entries in a vault** (`vault_entry_not_encrypted`, 422). It looks only at the form: a name of
   216 base64url characters, and one envelope of 160 characters in `client_meta`. It has no key, so it cannot tell more. The
   rule holds for a commit, each entry of a batch, a new folder and a rename; an upload is refused before its first block.
   The web and desktop apps say what to do, and do not retry.
2. **The server tells its limit for a vault file** (`max_vault_file_bytes` in the server information), which the vault page
   needs before it encrypts.
3. **A second implementation of the format** (`src/vault-core/oracle/vault_oracle.py`), written from `vault_format.md` without
   any code of the crate. It makes `vectors/vault-v1.json`; CI makes the file again, and the crate has to give every byte of
   it natively, in V8 and in Kotlin. It replaces the three scripts of AZ-4010, AZ-4012 and AZ-4659 and their tests.
4. **20,000 damaged inputs** on every run (`damaged()` in `src/vault-core/src/tests.rs`): headers and files with every bit
   flipped, cut, lengthened and written over. None opens, and the list of errors is the same natively and in V8.
5. **Two fuzz targets** to run by hand (`src/vault-core/fuzz/run.sh`), on the pinned stable toolchain.
6. **The memory of a file is measured**: one encrypted and one decrypted chunk, whatever the length.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4662_vault_refuses_plain_entries | Done | `components/02_tree/src/{vault_form,publish,service}.rs`, `03_transfer/src/{upload,commit,batch_response}.rs`, `11_http_api/src/{server_info,accept,port_error/files,registry/**}.rs`, `shared/{names/src/sealed,error/src/code}.rs`, `contracts/src/**`, `sync-core/src/wire_table.rs`, `desktop/daemon/src/pair_worker/outcome.rs`, `web/src/**` | `tree/vault_plain_entries.rs` (3), `vault_form.rs` (1), `names/tests/sealed.rs`, `transfer/vault_size.rs`, `outcome.rs` (1) | None |
| AZ-4015_vault_vectors_ci_gate | Done | `vault-core/{oracle,vectors}/`, `ci/vault-core-ci.sh`, `scripts/ci/install-tools.sh`, `.github/workflows/ci.yml` | `tests/vectors.rs` (4), `tests/uniffi/kotlin/Vault.kt` | Swift `NOT-RUN(H-MAC)` |
| AZ-4016_vault_fuzz_targets | Done | `vault-core/fuzz/` | `create/tests/tamper.rs`, `file/tests/hostile.rs` | No CI job, see below |
| AZ-4017_vault_perf_security_tests | Done | `vault-core/tests/memory.rs` (was `header_bounds.rs`) | 1 new | Unlock time on the server's CPU `NOT-RUN(HW-REF)` |

## AC Coverage

| AC | Test |
|----|------|
| AZ-4662 AC-1 | `tree::vault_plain_entries::a_batch_commits_the_encrypted_entry_and_refuses_each_readable_one_alone`; `vault_form::tests`; `transfer::vault_size` (an upload does not start) |
| AZ-4662 AC-2 | `a_readable_folder_or_new_name_is_refused_and_the_vault_root_is_renamed_as_before` |
| AZ-4662 AC-3 | `an_encrypted_file_is_copied_on_conflict_moved_renamed_and_restored`; `vault-core` `name::tests` (`is_sealed_name` holds for every name the core seals and for the server's copies of it) |
| AZ-4662 AC-4 | The vault root's rename in the test of AC-2; the unchanged tests of the tree, the transfers and the shares |
| AZ-4015 AC-1 | `oracle/vault_oracle.py` imports nothing of the crate. It uses the system's libsodium (Argon2id, XChaCha20-Poly1305) instead of three Python packages; BLAKE3 and the chunk stream are written out in it |
| AZ-4015 AC-2 | `tests::vectors` natively and in V8 (Node); Kotlin opens the vectors in `Vault.kt`. Chromium runs the same module: record `spikes/AZ-4013_vault_in_a_worker.md` |
| AZ-4015 AC-3 | Deliberate breaks, see below |
| AZ-4015 AC-4 | `NOT-RUN(H-MAC)` |
| AZ-4016 AC-1 | `create::tests::tamper::none_of_ten_thousand_damaged_headers_opens` |
| AZ-4016 AC-2 | `fuzz/run.sh header` and `run.sh entry`, 10 minutes each on the workstation: `header` 18,662,018 runs (103 MB of memory at most), `entry` 52,998,920 runs; no panic, no input over a second. The first header run began without a genuine header and never got past the first checks (18,820,206 runs, coverage 171); `run.sh` now starts each target from a genuine input (coverage 223), and the number above is that second run |
| AZ-4016 AC-3 | One digest of all errors in each of the two tests, checked natively and in V8 |
| AZ-4017 AC-1 | Memory: `memory::refused_costs_take_no_memory_and_accepted_ones_run_argon2id` (one derivation, below 8 MiB more). Time on the server's CPU: `NOT-RUN(HW-REF)`; browsers: 163 and 198 ms, record of AZ-4013 |
| AZ-4017 AC-2 | `memory::a_file_takes_the_memory_of_one_chunk_however_long_it_is`: below 3 MiB in chunks of 1 MiB, the size the apps use |
| AZ-4017 AC-3 | `tests::no_variant_carries_a_secret_typed_field`, `display_names_only_non_secret_fields`; `Key` has no `Debug`. The digests above hold the text of 30,000 errors |
| AZ-4017 AC-4 | `tests/wiping.rs` (AZ-4012), with the keys from `vault_oracle.py --keys` |
| AZ-4017 AC-5 | By type: `Key` and `Mac` have no `==`; the only comparison is `Mac::matches`, in constant time |
| AZ-4017 AC-6 | The vectors fix which random byte goes where, so none is used twice; `file::tests` and `web::tests` (a failing source, an array used twice); `vault-core-ci.sh wasm` (the module asks the browser for nothing); the lint rule against `Math.random` |

**Not built as the tasks say**, after the owner's direction of 2026-12-02 (tests of our own logic only, a fast CI):

- No fuzz job in CI and none at night (AZ-4016 AC-2). The targets are run by hand before a release or after a change of the
  parsers; `components/19_vault_core/tests.md` says so.
- No source gate for comparisons (AZ-4017 AC-5): the types do not allow one.
- No 10,000 wraps with the system's random source (AZ-4017 AC-6): that tests the operating system.
- The RFC 9106 vector is dropped (AZ-4015): it needs `p = 4`, which the crate refuses.

## Deliberate breaks

16 of 16 were caught by a test. Each break was made alone in the source, tested, and taken back.

| Where | Break |
|-------|-------|
| Server | a new file, a new revision, a new folder or a rename is not checked; only the envelope is checked, not the name; the vault root itself needs an encrypted name; an upload starts under a readable name; other keys beside the envelope are taken; anything may follow an encrypted name |
| Vault core | another label for the key of the names; one byte of the vector file; one digit of a key in it (the oracle refuses both as well); the seal of a header is not checked; bytes after a header are ignored; a chunk takes twice its memory; the random bytes of a file in another order |

## Code Review Verdict: PASS

`reviews/batch_236_loop2_review.md`

## Test Suite

The same jobs as CI, on the workstation, 2026-12-16: **green**.

- **Server and crates**: 4,328 tests passed, 68 skipped, with the coverage gate (88 % overall, every
  critical path above its minimum). The first coverage run failed its gate on `11_http_api/src/port_error` (75.92 %):
  measurements of an older build lay in the same folder and were counted too. The number is from a run after
  `cargo llvm-cov clean --workspace`.
- **Web**: 1,149 unit tests, 7 browser tests, the build, the generated client and the notices (`web-ci.sh` without its step that
  installs system packages).
- **Vault core**: the legs `native`, `wasm`, `uniffi` and `licences`.
- **Server with the feature `vault`**, with `test-clock` and with `test-holds`; lint, layering, offline SQL data, pinned tools,
  licences, `cargo deny`, the committed bindings.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The desktop app shows the vault folder as folders with unreadable names, and a file dropped into it stays unsynced with a message | AZ-4662 flagged concern | Leave everything with an encrypted name out of the desktop sync, so the vault stays an empty folder; comes with the web page, AZ-3954 | clear |

## Commit

`[AZ-4662] [AZ-4015] [AZ-4016] [AZ-4017] Vault: server rule, vectors`

## Next Batch: AZ-4018_vault_acceptance_review_package
