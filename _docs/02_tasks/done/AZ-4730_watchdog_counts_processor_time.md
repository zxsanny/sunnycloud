---
loop: 12
branch: dev
---
# CI watchdog: a silent step that still uses the processor is not ended as hung

**Task**: AZ-4730_watchdog_counts_processor_time
**Name**: Watchdog counts processor time
**Description**: `scripts/ci/watchdog.sh` treats processor time of the step as work, so the nightly fat-LTO link is not cut off.
**Complexity**: 2 points
**Dependencies**: None
**Component**: CI scripts
**Tracker**: AZ-4730
**Epic**: AZ-3621

## Problem
See `_docs/02_task_plans/settings-release-build-is-cut-off/problem.md`.

## Acceptance Criteria
**AC-1 (WD-1)**: Given a limit of 3 s, when a silent command computes for 8 s, then it ends with its own exit code 0.
**AC-2 (WD-2)**: Given a limit of 3 s, when a silent command waits, then it is STALLED with exit 124.
**AC-3 (WD-3)**: Every heartbeat line shows `cpu=<n>s`.
**AC-4 (WD-4)**: The nightly `settings-release` passes five nights in a row (after the loop).

## Tests
The fast check in `scripts/ci/README.md` (three commands, run at the loop: busy 0, idle 124, busy-then-hang 124). No new
test file (owner 2026-12-02: no infrastructure test work).

## Flagged concerns
| concern | policy/owner | status | severity |
|---|---|---|---|
| A spinning step runs until `timeout-minutes` | D1 | accepted-risk | low |
