# Batch Report

**Batch**: 173
**Tasks**: AZ-4570_import_hint_option_bool
**Date**: 2026-12-07
**Tracker**: AZ-4570 → In Testing (read back after the commit)
**Last cumulative review**: batches 167-170; batches 171-173 are reviewed after this commit (Step 14.5)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4570_import_hint_option_bool | Done | 9 files | sync-core-proto, sync-core, mobile_backup, sunnycloud-daemon: 539 pass, 18 skipped | None |

Per AC: AC-1 `BatchEntry.import_hint: Option<bool>` (`src/sync-core-proto/src/transfer.rs`); AC-2 `batch_body` writes the member only for `Some(b)`, the runtime refusal and its call in `small/run.rs` are deleted, `batch_body` no longer returns a `Result`; tested by `batch_commit_sends_a_set_import_hint_as_a_boolean_and_leaves_an_unset_one_out` (the test of the deleted refusal is removed: the type forbids the case); AC-3 `a_saved_batch_entry_reads_its_import_hint_from_null_a_boolean_or_no_member` (`src/sync-core-proto/tests/dto.rs`); AC-4 Kotlin bindings regenerated (`importHint: kotlin.Boolean?`), `mobile-check-bindings.sh` passes; AC-5 `sync_core_proto.md` 3.0.0 with change-log line, `uniffi_surface.md` converter line, `api_v1_surface.md` open point 29. No hand-written Kotlin, Dart or web code uses the field; the server is unchanged.

## Code Review Verdict: PASS

Low-effort diff review of the product code: no findings.

## Test Suite

CI-parity: PASS — `scripts/ci/rust-lint.sh` (9/9), `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, feature legs (581 pass, 0 fail), `scripts/ci/mobile-check-bindings.sh` (committed bindings match), `scripts/ci/check-coverage.sh` (3,939 run, 3,939 pass, 67 skipped; overall 90.37 %, critical paths at or above their floors).

## Discovered during implementation

none

## Commit

`[AZ-4570] import_hint is Option<bool> in the sync client (D21)`

## Next Batch: none buildable in `todo/`; the rest waits for N5, N7, N8, N9 or devices
