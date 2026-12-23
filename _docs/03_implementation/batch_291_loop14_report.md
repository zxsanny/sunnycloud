# Batch Report

**Batch**: 291 (loop 14, batches 2 and 3 of the plan together)
**Tasks**: AZ-4740_storage_machine_copies, AZ-4741_storage_machine_proofs, AZ-4742_storage_machine_routes
**Date**: 2026-12-22
**Tracker**: AZ-4740, AZ-4741, AZ-4742 → In Testing
**Last cumulative review**: none yet in this loop (due after the next batch)

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4740 | Done: `LentCopies`, the `lent_copies` job, tables `storage_copies`, `storage_questions`, `storage_erase_stops` | 21 `lent` (real PostgreSQL), `plan` 4 | none open |
| AZ-4741 | Done: random questions, `StoredAnswers` (04), questions repeated after 30 days | 21 `lent/prove` | none open |
| AZ-4742 | Done: 15 operations, auth class `StorageMachine`, OpenAPI and web types | 11 `it` 493 | none open |

## Code Review Verdict: PASS

`reviews/batch_291_loop14_review.md`

## Test Suite

On an exported copy of this commit's files: 4784 tests run, 4783 passed, 68 skipped, 1 failed. The failure was real:
`every_registered_janitor_cycles_at_200ms` found the new job without a configurable interval. It got one
(`lent_copies_interval`); that test and 99 related ones then passed, as did lint. After the review's fix to unanswered
questions the 22 `lent` tests passed. The complete suite with coverage was not repeated on this commit; it runs on the
merge with loop 15, before the push.

Lint, quick gates, `check-migrations.sh` (36 migrations), OpenAPI drift and web type check: OK.

## Discovered during implementation

- A server restored from an older database must accept copies a computer brings along: `held` adopts them.
- Deleting one account with many files must not count as a mass deletion.
- A computer that stops answering questions must not keep its proof (review, fixed).
