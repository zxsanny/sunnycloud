# Batch 168, loop 1: AZ-4515 repair in both directions

**Batch**: 168
**Tasks**: AZ-4515_damaged_file_repair (one worker)
**Date**: 2026-12-06
**Tracker**: AZ-4515 → In Testing after the commit

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4515 | Done | 13 repair tests (one per spec row, plus pacing, concurrent offers, a copy lost, a file being collected); real database, volumes, keyrings | review: 1 doc fixed, 3 moved to later specs |

## What was built

- Main server: `CopySource::needs_repair` (committed files marked unavailable, for an enrolled data server only) and
  `MainRepairIntake` (`RepairIntake`): an offer is eligible only for a committed, marked file; 04's `offer` checks it
  against the main record and installs it only when it passes and the held file does not, clearing the mark; one
  `blob_repaired` audit row with the blob and data server ids. Offers run one at a time.
- Data server: `CopyEngine::repair_step` (offers its verified copies of the needed files; a key not held is never
  offered) and `self_check_step` (walks held ids at a bytes budget per step, `check_budget` 512 MiB default; a damaged
  copy is fetched again through the copy engine's own transfers and counts only after 04 installed a passing copy; a
  copy that cannot be repaired is logged and left as it is).
- New audit kind `blob_repaired` with migration `20261206120000` (event check swapped additively; up, down and up
  again checked on a throwaway database).
- Details: `batch_168_AZ-4515_worker_notes.md`.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The needs list cannot carry a trustworthy stored length (21 may not read 04's layout; a damaged main file's length is unknown) | AC-1 | `RepairNeed` is blob id and key id; the data server offers its own copy's length, which 04 checks against the record | clear |
| 2 | A whole-file offer does not fit the proxy's body limit | AC-3 | piece-wise offers in AZ-4516 | clear |
| 3 | Audit write fails after the file is installed | AC-1 | the offer returns `Unexpected`; the file stays repaired | clear |
| 4 | A racy copy test compared the fetch order of two lanes | - | made order-independent | clear |

## CI parity

CI-parity: PASS, 2026-12-06:
- `rust-lint.sh`, quick checks (all five), `run-script-tests.sh`, `audit.sh`, `layering.py src`: OK
- migration `20261206120000` up, down, up on a throwaway database: OK
- `check-coverage.sh`: overall 90.28 %, critical paths OK. The first run failed on 24 timing-sensitive tests in components this batch does not touch, while the shared host's load average was 54 to 65; the re-run at lower load passed with every test green.
- vault and test-clock legs of `sunnycloud-server`, `test_hold`: OK

## Code Review Verdict

See `reviews/batch_168_loop1_review.md`.

## Next Batch

Batch 169 = AZ-4516 (the main server's routes for data servers, with piece-wise repair offers).
