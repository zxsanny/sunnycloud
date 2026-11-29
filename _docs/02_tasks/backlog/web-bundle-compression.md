---
kind: queue-item
order: 500
source: found in the cumulative review of batches 146-148
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-29
scanned:
---
# The web bundle is served compressed

## Problem
Neither the release Caddyfile (`deploy/compose/Caddyfile:66-74`, no `encode`) nor the API (`11_http_api/src/spa.rs`, no
compression layer) compresses the web app's files, and batch 147 turned `wasm-opt` off (+33 % on the `.wasm`). About
0.5 MB per first load; hashed assets are then cached for a year.

## Outcome
`encode zstd gzip` in the web-app `handle` of the release Caddyfile only (never on `/api`, so no compression oracle on
API answers), pinned by `deploy/tests/check-caddyfile.sh`; optionally binaryen pinned so `wasm-opt` can return.

## Code sections
`deploy/compose/Caddyfile`, `deploy/tests/check-caddyfile.sh`, `src/sync-core-wasm/Cargo.toml`, `scripts/ci/install-tools.sh`.

## Acceptance checks
A built asset fetched with `Accept-Encoding: gzip` comes back gzip; an `/api` answer never does.

## Needs
none

## Constraints
none
