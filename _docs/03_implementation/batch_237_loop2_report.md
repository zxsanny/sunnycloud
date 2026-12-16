# Batch Report

**Batch**: 237
**Tasks**: AZ-4018_vault_acceptance_review_package, AZ-3928_vault_integration_suite
**Date**: 2026-12-16
**Tracker**: both tasks In Testing with this commit
**Last cumulative review**: batches 234-236

Two devices now share a vault on the real server in a test: the server can neither read nor change anything in it, and an old
copy of the header is refused. The package for the outside security review is ready to hand over; the review itself waits for
the owner to book a firm (`OPERATOR_TODO.md` N20).

## What changed

1. **The whole path of a person with the largest file** (`vault-core`, `file/tests.rs`): a generated passphrase, a new vault, a
   100 MiB file, then opened again with the passphrase and with the recovery key. It replaces a test that only went there and
   back with one open vault.
2. **Two devices on the real server** (`src/server/tests/pipeline_vault.rs`, feature `vault`): one makes the vault and uploads,
   the other finds it, opens it and reads. Then the server swaps two files, the passphrase changes while the other device holds
   an old tag, and an old header comes back. CI runs it with the other tests of the vault build.
3. **The package for the reviewer** (`components/19_vault_core/review_package.md`): what to review, six questions, the results,
   the list for findings, and the text for people about what a vault does not protect against.
4. **The tests of the vault core run about five times faster** (one line in `src/Cargo.toml`).
5. **`layering.py` looks for `getrandom` with `cargo tree`.** It failed once another crate used the vault core with the
   system's random source: the list that `cargo deny` reads mixes the features of the whole workspace. The ban itself is
   unchanged, and a planted violation is still found.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4018_vault_acceptance_review_package | Done; the review `NOT-RUN(EXT)` | `vault-core/src/file/tests.rs`, `src/Cargo.toml`, `components/19_vault_core/review_package.md`, `OPERATOR_TODO.md` | 1 (replaces 1) | No firm is booked |
| AZ-3928_vault_integration_suite | Done | `server/tests/{pipeline_vault,vault_report}.rs`, `server/tests/vault_support/mod.rs`, `server/Cargo.toml`, `.github/workflows/ci.yml`, `components/20_vault_service/tests.md` | 1 new | None |

## AC Coverage

| AC | Test |
|----|------|
| AZ-4018 AC-1 | `file::tests::a_100_mib_file_opens_with_the_passphrase_and_with_the_recovery_key` |
| AZ-4018 AC-2 | `review_package.md`, "What to review" and "Results". The reviewer's receipt: `NOT-RUN(EXT)` |
| AZ-4018 AC-3 | The package says `NOT-RUN(EXT)` in its first lines and names the two conditions; AC-62 blocks v1.2 |
| AZ-4018 AC-4 | `review_package.md`, "What the vault does not protect against"; the vault page (AZ-3954) shows the short form |
| AZ-3928 AC-2, AC-4, AC-9 | `pipeline_vault::two_devices_share_a_vault_and_the_server_can_neither_read_nor_change_it` |
| AZ-3928 AC-1, AC-3, AC-5 to AC-8 | Tests of the tasks that built these parts; the list is in `components/20_vault_service/tests.md`, "Where each test lives" |
| AZ-3928 AC-10 | `NOT-RUN(EXT)`: the same gate as AZ-4018 AC-3 |

**Not built as the task says** (AZ-3928), after the owner's direction of 2026-12-02 (tests of our own logic only, a fast CI): no
second set of the same checks in the Compose tier with `e2e-ctl`. The cases run once, on PostgreSQL 18 and the real server
program. Not repeated there: the restore of a whole database backup (the old header is written back into its table, which is
what a device sees of it).

## Deliberate breaks

| Break | Outcome |
|-------|---------|
| The device ignores that the header is older than the one it knows | caught |
| Bytes of the vault's name are appended to the stored header | caught: the header does not open |
| A file's envelope is not compared with the id from the file's name | not seen, and rightly: the key of the file is bound to the same id and refuses the other file itself |
| The search through the tables gets a word that is in a header | found (`vaults: 1`) |

## Code Review Verdict: PASS

`reviews/batch_237_loop2_review.md`

## Test Suite

The jobs of CI that this batch touches, on the workstation, 2026-12-16: **green**. Lint; the vault core natively, in V8 and
through Kotlin, and its licences; the server with the features `vault`, `test-clock` and `test-holds`; the gates for pinned
tools, licences and offline SQL; layering. The full run with coverage comes before the branch is pushed.

## Discovered during implementation

None.

## Commit

`[AZ-4018] [AZ-3928] Vault: two devices, package for the reviewer`

## Next Batch: AZ-4025_mobile_vault_core_library, AZ-4026_mobile_vault_operations
