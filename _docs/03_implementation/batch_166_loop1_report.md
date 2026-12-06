# Batch 166, loop 1: AZ-4513 copy engine

**Batch**: 166
**Tasks**: AZ-4513_copy_engine (one worker, then a follow-up worker for the 04 and contract changes)
**Date**: 2026-12-06
**Tracker**: AZ-4513 → In Testing after the commit

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4513 | Done | 21: 15 copy tests (one per spec row, plus the space gauge); 04: 2 volume usage tests; real database, volumes, keyrings | review: 3 fixed, 1 moved to the backlog |

## What was built

- Main server: `MainCopySource` (`CopySource`): the wanted list in blob id order (committed files and retained
  replaced or deleted ones, every kind; never an upload in progress), stored bytes through 04, enrolled data servers
  only.
- Data server: `CopyEngine::copy_step`: skips held files, counts "waiting for key" without fetching, pulls missing
  files in byte ranges from the listed holders (the next holder continues at the same byte), keeps cut transfers in an
  owner-only staging folder, counts a file only after 04 installed it, bounded lanes, space limit and free-space floor,
  unreachable and refused reported apart with growing pauses. The link to holders is a trait (`CopyLink`); its HTTP
  side comes with AZ-4516 and AZ-4521.
- D22 (parent, 2026-12-06): the data server's volume is the record of what it holds; no bookkeeping database.
- Contract additions: `StoredBlobs::volume_usage` (`VolumeUsage`), `CopyStepSummary::waiting_for_space`.
  Details: `batch_166_AZ-4513_worker_notes.md`.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The main server's own copy is marked unavailable | AC-7 | not listed as holder, so no data server fetches bad bytes; AZ-4515 repairs it | clear |
| 2 | Files collected at once (`account_deleted`, `derived_removed`) | AC-3 | not wanted: they are not retained | clear |
| 3 | Lanes cannot be seen overlapping with the test double | NFR | untested; bounded by a `JoinSet` of `lanes` tasks | unclear |
| 4 | Volume usage walk on a very large first copy | AC-4 | backlog `data-server-volume-usage-at-scale.md` | clear |

## CI parity

CI-parity: PASS, 2026-12-06:
- `rust-lint.sh`, quick checks (all five), `run-script-tests.sh`, `audit.sh`, `layering.py src`: OK
- no migration in this batch
- `check-coverage.sh`: 3,837 tests, all passed; overall 90.34 %, critical paths OK
- vault and test-clock legs of `sunnycloud-server`, `test_hold`: OK

## Code Review Verdict

See `reviews/batch_166_loop1_review.md`.

## Next Batch

Cumulative review of batches 164-166, then AZ-4514 (removal delay and mass-delete stop).
