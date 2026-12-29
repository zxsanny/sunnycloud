---
kind: queue-item
order: 540
source: _docs/OPERATOR_TODO.md, D90
origin: operator
severity:
depends_on: []
status: claimed
loop: 58
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-29
---
# actions/setup-java 6 in the CI job of the phone app

## Problem
CI uses `actions/setup-java` 5.7.0. PR 7 (6.3.0) failed in four jobs on an old base; the reason is not known.

## Outcome
6.3.0 (2026-11-14, commit `d1374f8a…`) is on `dev`, or its refusal is written down with the reason.

## Code sections
`.github/workflows/ci.yml` (job `mobile`).

## Acceptance checks
1. The action is pinned by commit.
2. CI green, `mobile` included.

## Needs
none

## Constraints
Same Java version as today. Before taking it, look at the publishing date of every package the lock file changes.
