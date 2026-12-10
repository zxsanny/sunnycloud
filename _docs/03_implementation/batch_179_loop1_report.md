# Batch Report

**Batch**: 179
**Tasks**: AZ-4610_conflict_revision_and_file_time
**Date**: 2026-12-10
**Tracker**: AZ-4610 → In Testing (read back after the commit)
**Last cumulative review**: batches 174-176; next: batches 177-179, due now

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4610_conflict_revision_and_file_time | Done; server leg NOT-RUN | `src/shared/clock` (`rfc3339.rs`, moved from `11_http_api`), `src/components/11_http_api` (imports), `src/sync-core-proto`, `src/sync-core`, `src/mobile_backup`, `src/desktop/daemon/src/pair_worker/uploads.rs`, Kotlin bindings | extended in all touched crates | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Pass | `upload_commit.rs`, `dto.rs`; the daemon's conflict test makes no `lookup_revisions` call any more; the mobile large-file path stores the revision |
| AC-2 | Pass | Request bodies of `POST /commits` and `commits:batch` carry the time, `POST /uploads` does not |
| AC-3 | Pass | `pair_worker/tests/uploads.rs`, `run_backup/routing.rs`: the time of the hashed content, large and small |
| AC-4 | Pass | A saved batch without the field loads |
| AC-5 | Pass | `download_verified.rs`, unit tests of `mtime_ns_of`; a time out of range gives none |
| AC-6 | Pass | One implementation in `sc_clock`; the server imports it |
| AC-7 | Pass | Bindings regenerated, `mobile-check-bindings.sh` |
| AC-8 | Pass | `sync_core_proto.md` 4.0.0, `sync_api.md` 1.6.0, `host_traits.md` 1.2.0, `sc_clock.md` 1.1.0, `api_v1_surface.md`, `data_model.md` |

The test against the real server (`sync-core/tests/real_stack/tree.rs`) is extended and compiles; it needs the server stack: NOT-RUN.

## Discovered during implementation

| What | Spec ref | Handling | Clear? |
|------|----------|----------|--------|
| A vault client that sent the time would tell the server when a secret file was changed | AC-8 | Constraint added to AZ-4026 and AZ-3954 | clear |
| The first version of the mobile conflict path dropped the revision | AC-1 | Fixed: stored, as for a small file | clear |

## Code Review Verdict: PASS

Reviewed inline over the whole source diff (generated bindings left out). No open finding.

## Test Suite

CI-parity: PASS. Linux: `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `audit.sh`, `rust-lint.sh`, `check-coverage.sh` (4,007 tests), the `vault`, `test-clock` and `test_hold` legs, `mobile-check-bindings.sh`. The commit was also built, linted and tested alone (238 daemon tests). Windows: daemon clippy clean, whole daemon suite green (129 unit, 16 integration). Both full runs included the file-layer calls of AZ-3905, which are not in this commit.

## Commit

`[AZ-4610] Conflict answer keeps its version, files keep their date`

## Next: cumulative review 177-179, then AZ-3905 (change applier)
