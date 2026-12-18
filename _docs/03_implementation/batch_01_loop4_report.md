# Batch Report

**Batch**: 1 (loop 4, worktree `loop/4-waiting-requests-per-person`)
**Tasks**: AZ-4704_writes_per_person
**Date**: 2026-12-18
**Tracker**: AZ-4704 → In Testing (read back after the commit)
**Last cumulative review**: none in this loop (one batch)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4704_writes_per_person | Done | 20 source/test files, 2 generated, 3 contracts | 5 new unit + 1 new router test; 11 crate 571/571 | None open |

What changed: 11 counts each person's state-changing requests (session or device; admin included) on the public
listener, except block and staged uploads, in a route layer after auth and before the body limits
(`write_cap.rs`, `registry/mount.rs`). One more than `max_writes_per_account` (new key, default 16, 1–1000) is 503
`overloaded` with `Retry-After: 1`; the handler never runs, no body byte is read. The realtime socket counter became
the shared `account_cap.rs` (one counter type for both caps). Counted operations list `overloaded` in the OpenAPI
document (`registry/document.rs`); `openapi.json` and `schema.d.ts` regenerated.

AC coverage:

| AC | Test |
|----|------|
| AC-1 refused untouched, 503 + Retry-After 1 | `tests/it/write_cap.rs` (status, code, header, handler count stays 4) |
| AC-2 another person passes | same test, admin session at the member's cap |
| AC-3 freed slot admits the retry | same test, retry after one write ends; `account_cap.rs` unit tests (drop frees, no entry left) |
| AC-4 reads, uploads, non-persons not counted | `write_cap::tests::reads_uploads_already_capped_and_callers_without_a_person_are_not_counted`; GET at the cap in the router test |
| AC-5 documents | `write_cap::tests::only_counted_operations_document_the_overloaded_answer`; `registry/vault.rs` statuses |
| AC-6 normal clients under the cap | code reading: desktop one run per folder pair (`desktop/daemon/src/feed_loop/mod.rs:226`), each pass sequential; web staged uploads not counted, one large file at once and one batch commit (`web/src/lib/transfer/jobs.ts:124-130`); phone backup sends one request at a time (no concurrent task in `mobile_backup/src`) |

## Code Review Verdict: PASS_WITH_WARNINGS

Two findings: no start check that the cap is below `db_pool_max` (nit, fixed: documented in the key comment and the
helper table); the desktop reads `overloaded` on a tree write as unexpected and waits its own backoff instead of
`Retry-After` (pre-existing, follow-up queue item at loop close).

## Test Suite

- 11 crate: 571 passed, 0 failed (lib 119, it 451, auth_before_body 1).
- `sc_config`: all passed. Web: lint, typecheck (0 errors), 1246 unit tests passed.
- Workspace (`check-coverage.sh`, 16 threads on the shared dev DB): 4489 run, 4472 passed, 17 failed, 68 skipped.
  The 17 are environmental: 12 transfer and sync-feed tests ran out of DB connections ("too many clients") and pass
  when re-run at 4 threads (322 passed, 2 skipped); 5 `server::pipeline_db_restore` tests need `pg_dump`, and this
  machine has no PostgreSQL client (not run here; CI runs them).
- Coverage gate on the same run: overall 89.09% (minimum 75%), every critical path at or above 90%, 11 crate 96.99%.
- Clippy `-D warnings` on all CI legs that build changed crates, `cargo fmt --check`, supply-chain checks: clean.
- CI-parity: PASS, with the 5 restore tests not run (environment).

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The ordering test of `POST /commits` sent 1000 commits from 50 concurrent clients of one person, which the cap now refuses | AZ-4704 AC-1, WR-1 | The test is about feed order, not the cap: it runs with a cap of 50 (`datapath/ordering.rs`); real clients send at most ~9 at once (AC-6) | clear (AC-1 states the refusal) |
| 2 | The desktop treats `overloaded` on a write as an unexpected error: the pass ends with a warning and retries after its own backoff | AZ-4704 Excluded | Follow-up queue item: map `overloaded` as retryable with `retry_after` in sync-core | clear (Excluded line) |
| 3 | In the web app a refused interactive write shows the app-level notice (any 503) and the person repeats it | AZ-4704 AC-6 | Unchanged: not reachable in normal use under 16 | clear (AC-6) |
| 4 | The phone apps' reaction to a 503 on a write is not verified | AZ-4704 Flagged concerns | Left open; the backup sends one request at a time, so it stays under the cap | clear |

## Commit

`[AZ-4704] Cap writes under way per person` — body: one line + `Loop: 4`.

## Next Batch: All tasks complete
