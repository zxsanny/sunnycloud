---
kind: queue-item
order: 500
source: found in batch 146 (AZ-4021 worker)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-29
scanned:
---
# The test harness can read the proxy: caddy's disk and its byte counters

## Problem
AZ-4021 AC-5 ("the proxy container's disk grows by at most 100 MB" during a 5 GiB transfer) passed only by a host-side
measurement: e2e-ctl's `INSPECTABLE` list (`tests/tools/e2e-ctl/ctl_actions.py:52`) has no caddy entry, so the consumer
case is NOT-RUN(NO-SERVICE). The "Proxy byte counters" of `_docs/02_document/tests/environment.md:200` need a Caddy access
log that the release Caddyfile does not enable.

## Outcome
An e2e-ctl action that reports the caddy container's writable-layer and volume sizes; the edge suite's AC-5 disk case
runs through it. A decision on the byte counters: an access log in the test stack only (an environment placeholder of the
one release file), or the counters dropped from `environment.md`.

## Code sections
`tests/tools/e2e-ctl/ctl_actions.py`, `tests/consumer/suites/edge/`, `deploy/compose/Caddyfile`, `environment.md`.

## Acceptance checks
The AC-5 disk case runs and passes on the core stack.

## Needs
none

## Constraints
The release file stays one file for release and test.
