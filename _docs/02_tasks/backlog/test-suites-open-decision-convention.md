---
kind: queue-item
order: 500
source: found in the cumulative review of batches 140-142 (findings 9 and 10)
origin: agent
severity: low
depends_on: []
status: blocked
blocked_on: D20 (owner 2026-12-02: no infra or integration-layer test work; parked, not deleted)
created: 2026-11-28
scanned: 2026-12-07
---
# One convention for cases that wait on an owner decision, and one reset budget rule

## Problem
The decoder suite names a case that asserts the spec while an owner decision is open `known_failure_*` and keeps it out
of the gate (`scripts/ci/decoder-suite.sh:38-42`); the sync real-stack suite ran its two open-decision cases as FAIL
(`src/sync-core/tests/real_stack/tree.rs:261`, `:323`; AZ-4400 and D11, both closed by batch 145), so its driver exits 1
while any such case is open and a new regression cannot be told apart by the exit code (`tests/tools/sync-core-suite.sh:111`,
`:142`). No case waits on a decision today (2026-11-29); the convention matters for the next one. Also the reset
budget: the Rust suite turns e2e-ctl's 500 "ERROR: reset took..." into a pass by matching the text
(`src/sync-core/tests/stack_support/ctl.rs:94-106`), while the Python suites fail on it (`tests/consumer/stackkit.py:345`),
so the 60 s budget holds in one harness only.

## Outcome
Both suites mark open-decision cases the same way and keep them out of the gate with a listed reason; e2e-ctl reports
an over-budget reset as its own field and both harnesses treat it the same way.

## Code sections
`scripts/ci/decoder-suite.sh`, `tests/tools/sync-core-suite.sh`, `src/sync-core/tests/real_stack/`, `src/sync-core/tests/stack_support/ctl.rs`,
`tests/tools/` (e2e-ctl reset), `tests/consumer/stackkit.py`, `scripts/ci/README.md`, `tests/README.md`.

## Acceptance checks
A run with only the open-decision cases failing exits 0 and lists them; an over-budget reset is reported the same way
by the Rust and the Python harness.

## Needs
none

## Constraints
none
