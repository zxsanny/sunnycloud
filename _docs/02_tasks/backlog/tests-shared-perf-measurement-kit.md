---
kind: queue-item
order: 500
source: found in batch 140 (review finding 2, `_docs/03_implementation/reviews/batch_140_loop1_review.md`)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-28
scanned:
---
# One shared helper for perf measurements in the consumer suites

## Problem
`host_line` is copied in `tests/consumer/suites/worker/h2cases.py` and `suites/operator_cli/perfdata.py`, and the two `record_measured` helpers write different shapes into `metrics.json` `measurements` (raw values vs value/target/fail_above/verdict), so the REF-SRV replay reads two shapes.

## Outcome
One module (for example `tests/consumer/perfkit.py`, copied into the consumer image) with `host_line`, a verdict helper and `record_measured` writing one shape; the worker and operator_cli suites use it.

Also the Rust side (cumulative review 140-142, finding 3): seven copies of `percentile` / `host()` / `verdict` in
`src/components/07a_quota/tests/perf_hot_row.rs:74-79,215-237,283-296`, `08_media_jobs/tests/media_perf/perf_support.rs:23-27,68-76`,
`src/server/tests/scheduler_overhead.rs:245-260`, `03_transfer/tests/perf/load.rs:57,64`, `04_blobstore/tests/perf/load.rs:31,81`,
`06_sharing/tests/share_perf/load.rs:12,55`, `07_admin/tests/admin_perf/load.rs:8,16,50`; 07a's `verdict` already has another
signature. Dev-only shared crates exist (`sc_testdb`, `sunnycloud-testkit`), so one Rust perf kit can live there.

## Code sections
`tests/consumer/suites/worker/h2cases.py`, `tests/consumer/suites/operator_cli/perfdata.py`, `tests/consumer/Dockerfile`, the PT cases that call them, `_docs/_process_leftovers/2026-11-14_ref-srv-timing-not-run.md` (replay text).

## Acceptance checks
Every PT case's `measurements` entry has the same shape (Python and Rust); the seven Rust suites use one dev-only kit; the worker suite (h2) and the operator_cli suite (core) pass.

## Needs
none

## Constraints
The NOT-RUN(HW-REF) twins and their bounds stay as they are.
