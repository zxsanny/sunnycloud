---
kind: queue-item
order: 500
source: found in the batch 146 review (AZ-4021)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-29
scanned:
---
# Large-data consumer cases leave the `core` profile before CI runs it

## Problem
`tests/consumer/suites/edge/test_edge_large_bodies.py:118` uploads and downloads 5 GiB through Caddy on every `core` run
(about 3.2 minutes; AZ-4021 AC-5). `_docs/02_document/tests/environment.md:334` keeps `core` "with small data" for the
GitHub-hosted runner (a 14 GiB-class disk). CI does not run the core stack today (no `tests/run.sh` in
`.github/workflows/`), so nothing fails yet; the first CI job that runs `core` will.

## Outcome
Cases that move gigabytes carry one marker or profile (the `blobs-large` or `perf` tier of environment.md) and are left
out of `core` on the hosted runner, still run on REF-SRV; the local default stays as it is or follows the same rule.

## Code sections
`tests/consumer/suites/edge/test_edge_large_bodies.py`, other `GiB` cases under `tests/consumer/suites/`, `tests/run.sh`,
`environment.md`.

## Acceptance checks
A `core` run on a 14 GiB disk passes; the 5 GiB case runs in the large tier.

## Needs
none

## Constraints
Due before a CI job runs the core stack.
