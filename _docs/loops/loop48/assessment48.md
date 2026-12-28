# Feature assessment — loop 48

loop: 48
feature: rust-full-test-run-time
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | A run with 18 tests at once is recorded: wall, summed, processor time, what tests wait for | covered | `test_time_analysis.md`, "Measured again on 2026-12-28" |
| 2 | Each cause is fixed, or listed with the reason it stays | covered | the two lists of that section |
| 3 | The long tests with seconds, criterion, everyday size and what is lost | covered | `_docs/02_task_plans/rust-full-test-run-time/long_tests.md`; the everyday seconds are estimates |
| 4 | A second run under the same conditions beside the first | covered | the same table: 485.4 s and 347.2 s; the power guard gave the second run fewer cores |
| 5 | No test shortened, moved or removed | covered | the diff changes no size and no assertion; one hang guard went from 10 s to 60 s |
| 6 | The short versions | waits for the owner | D89 |
| 7 | The missing index found on the way | out of scope | queue item `revision-delete-missing-index` |
