# Batch Report

**Batch**: 292 (loop 14, batches 4 and 5 of the plan together)
**Tasks**: AZ-4743_storage_machine_program, AZ-4744_storage_machine_repair, AZ-4745_storage_machine_pages
**Date**: 2026-12-22
**Tracker**: AZ-4743, AZ-4744, AZ-4745 → In Testing
**Last cumulative review**: `cumulative_review_batches_290-292_loop14_report.md` (with this batch)

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4743 | Done: `sunnycloud storage-machine join, run, status`, the setup package `deploy/storage-machine`, the guide `lend_disk_space.md` | `lent/program.rs`, `pipeline_storage_machine` (the real program against the real server) | none open |
| AZ-4744 | Done: a damaged file is asked back from a proven copy and installed after the server's own check; one sending side for data servers and lent computers | `lent/repair.rs` 4, `lent/program.rs` 1 | none open |
| AZ-4745 | Done: "Storage you lend" on the Account page, the "Lent computers" tab for administrators, rows pushed over the live channel, ADR-023, AC-27, privacy and deletion texts | web 1390, 11 realtime | none open |

## Code Review Verdict: PASS

`reviews/batch_292_loop14_review.md`

## Test Suite

Server: 4800 tests run, 4800 passed, 68 skipped, with coverage (overall 86.03%, every critical path above its minimum). The two feature builds: 293 and 303 passed, 8 of the test
hold. Web: 1390 unit tests and 9 browser specs passed, production build, licence notices and API match OK. Lint, type check and
the quick gates OK. The real program and package: `_docs/loops/loop14/smoke14.md`, 9 of 9.

## Discovered during implementation

- The data servers tab of the administrator never opened the live channel by itself, so its rows did not move; fixed with the same change.
- A computer that vanishes in the middle of a repair leaves its part on the server, as a data server does (security audit, F2).
- A request without a stub in the admin page tests made the test runner fail although every test passed; fixed.
- The local stacks had no folder for repairs; production has one.
