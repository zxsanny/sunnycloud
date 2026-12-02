---
kind: queue-item
order: 400
source: found in the batch 146 review (AZ-4021)
origin: agent
severity: medium
depends_on: []
status: ready
blocked_on: operator OK to reload the live MVP edge (sunnycloud-mvp-caddy)
created: 2026-11-29
scanned:
---
# The MVP edge (`Caddyfile.mvp`) takes the release Caddyfile's hardening

## Problem
The live MVP edge `deploy/compose/Caddyfile.mvp` (drive.zxsanny.com) predates two fixes of the release file (batch 146):
its `/api` routes use `path` matchers, which ignore case, decode `%XX` and merge slashes, so `/API/...`, `/%61pi/...` or
`//api/...` reach the API with no CSP (the MVP API serves no HTML, so today they get a JSON 404); and (fixed in batch 156,
AZ-4435: its CSP now equals `deploy/compose/csp.txt`, including `object-src 'none'`; the edge takes it at the next reload). It also has no response timeout on the realtime route.

## Outcome
`Caddyfile.mvp` matches `/api` and `/api/v1/realtime` on the raw URI as the release file does, carries the 16 §5 string,
and the realtime route has `response_header_timeout 60s`; `deploy/tests/check-caddyfile.sh` (with `CADDYFILE=`) or an
equivalent check covers it; the MVP edge is reloaded once, with the operator's OK.

## Code sections
`deploy/compose/Caddyfile.mvp`, `deploy/compose/compose.mvp.yml`, `_docs/04_deploy/mvp_runbook.md`.

## Acceptance checks
After the reload, `/API/x` on drive.zxsanny.com carries the CSP, `/api/v1/server-info` none, and the WebSocket still connects.

## Needs
The operator's OK to reload the live MVP edge.

## Constraints
Never restart `sunnycloud-mvp-*` without that OK.

## Added by the cumulative review of batches 152-154 (C11)
`deploy/compose/Caddyfile.mvp` has no `encode`: take the release Caddyfile's `encode zstd gzip` on the web `handle` only (AZ-4420), never on `/api`, and pin it in `deploy/tests/check-caddyfile.sh`.
