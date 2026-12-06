# Batch 165, loop 1: AZ-4511 data server enrolment and tokens

**Batch**: 165
**Tasks**: AZ-4511_data_server_enrolment (one worker; the parent closed its open points in contracts and `sc_ids`)
**Date**: 2026-12-06
**Tracker**: AZ-4511 → In Testing after the commit

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4511 | Done | 21: 10 unit, 13 enrolment, 1 enrolment log test (plus key delivery's 20 + 1 unchanged); `sc_ids` prefix table | review: 4 fixed, 1 moved to AZ-4521 |

## What was built

- `MainEnrolment` (`add`, `join`, `list`, `rotate`, `revoke`) and `MainAuthenticator` in 21, statements in
  `enrolment/repo.rs`; on the data server, `DataServerCredentials` (key pair through 04's `new_recipient`, the seed, id
  and token in an owner-only folder).
- Join codes and tokens of their own `sc_ids` kinds, stored only as SHA-256; join refusals counted
  (`data_server_join_refusals_total`).
- Restore of an older database (AC-6): enrolments bound to 05's database epoch; older ones refused and listed with
  `needs_new_enrolment`.
- Contract additions: `DataServerView::needs_new_enrolment`, `EnrolmentError::InvalidName`.
  Details: `batch_165_AZ-4511_worker_notes.md`.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | A public key the KEM refuses at `join` | AC-2 | `JoinRefused`, counted like a bad code | unclear (one answer is the safe reading) |
| 2 | Join code lifetime | AC-1 | constructor setting, 15 min default; AZ-4521 types it | clear |
| 3 | The first account of an empty installation raises the epoch | AC-6 | an enrolment made before any account exists must enrol again; documented | clear |
| 4 | Concurrent requests during a token rotation | AC-4 | AZ-4521 keeps the previous token until the new one works | clear |

## CI parity

CI-parity: PASS, 2026-12-06 (host load average 45 to 74 from other projects):
- `rust-lint.sh`, quick checks (all five), `run-script-tests.sh`, `audit.sh`, `layering.py src`: OK
- no migration in this batch
- `check-coverage.sh`: 3,820 tests, 3,819 passed; `migrate_interrupted` failed at load 74 (it counts migrator
  backends of the whole shared cluster) and passed alone (backlog `load-sensitive-containment-and-hold-tests`); gate on
  this run's data: overall 91.19 %, critical paths OK
- vault and test-clock legs of `sunnycloud-server`, `test_hold`: OK on a re-run. The first run failed because the
  parent rebuilt `sunnycloud-server` with other features beside the running legs (friction note); nothing in the
  product was involved

## Code Review Verdict

See `reviews/batch_165_loop1_review.md`.

## Next Batch

AZ-4513 (copy engine and copy source).
