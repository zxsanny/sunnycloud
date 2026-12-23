# Batch Report

**Batch**: 285
**Tasks**: AZ-4733_team_shared_pool (people without a limit of their own share the free space of the server's file disk)
**Date**: 2026-12-21

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4733_team_shared_pool | Done: `default_quota` optional and unset by default; `shared_free` in the quota view; the shared space on the meter, the account card and the Quotas tab | contracts, config, 04, 07a, 03, 07, 11, 12, web, deploy examples, docs | 3 on PostgreSQL in 07a, 1 unit in 04, 1 in 03, 4 web | none open |

## Code Review Verdict: PASS_WITH_WARNINGS

`reviews/batch_285_loop13_review.md`: two wrong sentences fixed, three notes accepted.

## Test Suite

- Rust, CI-parity: rust-lint 9/9 and the five supply-chain and SQL checks PASS. 4,737 tests with coverage on a private
  PostgreSQL: 4,730 passed, 7 failed for the machine's sake and passed on the re-run (six video tests: the per-user space
  limit of `/tmp` was reached; `pipeline_data_servers` timed out under load). Gate PASS: 87.91% overall, every critical
  path above its minimum.
- Feature legs: test-hold, vault, test-clock PASS.
- Web: eslint, prettier, svelte-check clean; 1,366 unit tests, 9 browser specs, OpenAPI snapshot and client in step, audit clean.
- Not run: the container suites of `tests/` (they now start with a typed 100 GiB limit, as before) and the clients' tests (no client code changed).

## Discovered during implementation

| # | Scenario or question | Proposed handling | clear / unclear |
|---|----------------------|-------------------|-----------------|
| 1 | An empty `SUNNYCLOUD_DEFAULT_QUOTA=` is a configuration error, not "unset" | Kept: every key behaves so, and the message names the key | clear |
| 2 | A second local stack could not run beside another session's | `ACC_NAME` added to `acceptance-lib.sh` | clear |

## Commit

`[AZ-4733] People share the real free space of the server`. Body: one line + `Loop: 13`.

## Tracker

AZ-4733 to In Testing after the commit.
