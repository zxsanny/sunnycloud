# Batch 167, loop 1: AZ-4514 removal delay and mass-delete stop

**Batch**: 167
**Tasks**: AZ-4514_removal_delay_and_mass_delete_stop (one worker)
**Date**: 2026-12-06
**Tracker**: AZ-4514 → In Testing after the commit

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4514 | Done | 21: 14 removal tests (one per spec row, plus owners line before offer, old enrolment folders, defaults); 04: 3 held-copy tests; real database, volumes | review: 2 moved to later specs |

## What was built

- D23 (parent, 2026-12-06, with a second opinion): the data server records each copy's account and kind (user file,
  or preview, thumbnail, transcode) when it installs it, as owner-only files `<book root>/<id>/owners/<account>`,
  written before 04's `offer`.
- `RemovalKeeper::removal_step`: account erasure first (positive mark only, also during a stop and holds), holds
  (replica behind, unreadable or empty; main clock off by more than an hour or unknown), marking of gone copies from
  batched replica lookups with a per-step budget, the mass-delete stop (200 user files in 24 h by default, survives a
  restart), removals after the delay on the data server's own clock (30 days, floor 7). `release()` and
  `keep_files()` for the operator command; `clear_old_enrolments` for the run loop.
- 04: `StoredBlobs::held_ids` and `remove_held`.
- Ports `ReplicaLag` (AZ-4518) and `MainClockSkew` (AZ-4516, AZ-4521). Details: `batch_167_AZ-4514_worker_notes.md`.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | `audit_log` may only be read through `sc_audit` (CI gate) | AC-6 | read through `AuditReader::export`, only when an account with copies has no row | clear |
| 2 | A copy installed while the account is `deleting` | AC-6 | the owners file stays until the row is gone, so later steps erase it | clear |
| 3 | Thumbnails are derived files too | AC-3 | every `derived` row counts as derived | clear |
| 4 | The wanted list offers files of a `deleting` account | AC-6 | spec note in AZ-4516 | clear |

## CI parity

CI-parity: PASS, 2026-12-06:
- `rust-lint.sh`, quick checks (all five), `run-script-tests.sh`, `audit.sh`, `layering.py src`: OK
- no migration in this batch
- `check-coverage.sh`: 3,865 tests, all passed; overall 90.35 %, critical paths OK
- vault and test-clock legs of `sunnycloud-server`, `test_hold`: 581 passed

## Code Review Verdict

See `reviews/batch_167_loop1_review.md`.

## Next Batch

Batch 168 = AZ-4515 (repair of damaged files in both directions).
