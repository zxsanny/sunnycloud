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

## Code sections
`tests/consumer/suites/worker/h2cases.py`, `tests/consumer/suites/operator_cli/perfdata.py`, `tests/consumer/Dockerfile`, the PT cases that call them, `_docs/_process_leftovers/2026-11-14_ref-srv-timing-not-run.md` (replay text).

## Acceptance checks
Every PT case's `measurements` entry has the same shape; the worker suite (h2) and the operator_cli suite (core) pass.

## Needs
none

## Constraints
The NOT-RUN(HW-REF) twins and their bounds stay as they are.
