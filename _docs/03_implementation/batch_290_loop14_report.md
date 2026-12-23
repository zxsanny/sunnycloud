# Batch Report

**Batch**: 290 (loop 14, batch 1)
**Tasks**: AZ-4739_storage_machine_enrolment (join code, token, removal, permission to lend)
**Date**: 2026-12-22
**Tracker**: AZ-4739 → In Testing (read back)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4739_storage_machine_enrolment | Done: `StorageLending`, `StorageMachineAuthenticator` (contracts, 21), two token kinds, the account hook "21", tables `storage_machines` and `storage_lending_permissions` | migration, contracts, ids_hashing, 21, server, docs | 21 `lending` 9 (real PostgreSQL), hook order 1, token kinds 1 | none open |

Nothing uses the new parts yet: routes come with AZ-4742, the program with AZ-4743, the pages with AZ-4745.

## Code Review Verdict: PASS

`reviews/batch_290_loop14_review.md`

## CI-parity gate

On an exported copy of exactly this commit's files, 2026-12-22:

- `rust-lint.sh` and the quick gates (pinning, licence, no `now()`, database gates, audit SQL): OK.
- `check-coverage.sh`: 4754 tests passed, 68 skipped; every critical path at or above its minimum.
- `vault`, `test-clock` and `test_hold` test legs: OK.
- `check-migrations.sh`: 35 migrations applied, reverted and applied again.

An earlier full run found that the account hook could not insert the lending permission in the account's own scope; the
row policy was corrected. One more run was spoiled by a database left beside the test databases and was repeated.

## Discovered during implementation

none
