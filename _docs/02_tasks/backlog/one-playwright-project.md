---
kind: queue-item
order: 500
source: found in the cumulative review of batches 146-148
origin: agent
severity: low
depends_on: []
status: blocked
blocked_on: D20 (owner 2026-12-02: no infra or integration-layer test work; parked, not deleted)
created: 2026-11-29
scanned: 2026-12-07
---
# One Playwright project, or a written role for the MVP acceptance one

## Problem
Two Playwright projects now exist, each with its own lockfile: the MVP acceptance project `tests/e2e/` (against the
stand-in `server/web-server.ts`, which differs from release: exact `/api` gets the index (`:111`), the D16 paths get the
index, hashed assets `no-cache` (`:29`)) and the web harness `src/web/tests/e2e/` (batch 148, against the real api image
behind the release Caddyfile). No doc says which owns what.

## Outcome
`tests/README.md` states the acceptance project's role (MVP acceptance on a laptop) or its smoke moves into the `web`
profile and the project is retired; one Playwright version pin either way.

## Code sections
`tests/e2e/`, `src/web/tests/e2e/`, `tests/README.md`, `_docs/04_deploy/acceptance.md`, `scripts/dev/acceptance-*.sh`.

## Acceptance checks
One documented owner per Playwright case; one version pin.

## Needs
none

## Constraints
none
