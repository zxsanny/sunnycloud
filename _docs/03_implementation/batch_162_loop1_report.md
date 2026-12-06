# Batch 162, loop 1: AZ-4512 and the D15 test-harness guard

**Batch**: 162
**Tasks**: AZ-4512_stored_file_check_and_install (one worker); owner decision D15 (the test-harness guard, parent)
**Date**: 2026-12-06
**Tracker**: AZ-4512 → In Testing after the commit; AZ-4538 created (KeyringTransfer, split out)

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4512 | Done (KeyringTransfer moved to AZ-4538) | 15 stored-form tests on a real volume and database; all 04 tests | review: 3 fixed, 1 moved |
| D15 guard | Done | `sc_db` lib, `sc_observability` db test, a harness user (quota): pass; refused the local server while it held a leftover database | none |

## What was built

- `FileStoredBlobs` (04, `contracts::StoredBlobs`): stored bytes by id, whole or by inclusive range, from one open file
  (AC-1); a check through the reader's own header, key and chunk verification, no second decrypt path (AC-2); offers
  staged under `<id>.stage-<random>`, synced, checked, renamed and the folder synced (AC-3); a held file that passes is
  kept (AC-4); on the main server an install or a passing held file clears the unavailable mark (AC-5); a key id the ring
  does not hold is `KeyNotHeld`, looked up before any file is read (AC-7). AC-6: callers own the refusal (spec aligned).
  Details: `batch_162_AZ-4512_worker_notes.md`.
- D15: `sc_db::test_server::refuse_unless_test_server` (feature `test-server-guard`), called before `sc_testdb`, the
  `sc_db` tests and the observability db test change anything; a server holding a database other than `postgres`,
  `template0`, `template1`, `sc_testdb_*` or `sc_db_*` is refused with a message naming it. The local test server's
  leftover `sunnycloud_lint` (an empty migrated schema) was dropped with the owner's OK.

## Decisions

- D17 (owner, 2026-12-06, "Hybrid post-quantum"): key ring and secrets sealed with HPKE and X-Wing; `age` 0.13
  deprecates X25519, and the `hpke` crate gives the same suite with about 11 new crates instead of 50. Built in AZ-4538.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | Where a data server keeps key files it receives; the ring loads only configured ids | AZ-4512 (now AZ-4538) | one key folder, one file per id, key check file last; in AZ-4538 Scope | clear |
| 2 | A staged file left by a crash uses space and is only counted by the orphan sweeper | AC-3 | backlog with the orphan sweeper | clear |
| 3 | An active attacker at the proxy is not stopped by any sealing | D11, D17 | flagged in AZ-4538 (`revisit-security`): sign each bundle | unclear (owner later) |

## CI parity

CI-parity: PASS, 2026-12-06:
- `rust-lint.sh`, `layering.py src`, `run-script-tests.sh`: OK
- quick checks: `check-db-gates` first failed on the new system-scope module; reviewed and allowlisted; all five OK
- `check-coverage.sh`: 3,759 tests, 3,758 passed; `hold_exhaustion` failed at host load 40-50 and passed alone
  (backlog `load-sensitive-containment-and-hold-tests`); gate on this run's data: overall 91.15 %, critical paths OK
- vault and test-clock legs of `sunnycloud-server` (no fail-fast), `test_hold`: OK

## Code Review Verdict

See `reviews/batch_162_loop1_review.md`.

## Next Batch

AZ-4538 (key ring transfer with the contract change to a 1,216-byte key; rule 6: alone in its batch), then AZ-4511.
