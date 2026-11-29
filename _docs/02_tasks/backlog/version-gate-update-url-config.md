---
kind: queue-item
order: 300
source: found in batch 148 (AZ-3950 worker, FT-P-79 step 3)
origin: agent
severity: high
depends_on: []
status: ready
blocked_on:
created: 2026-11-29
scanned:
---
# The minimum client version cannot be enabled: `serve` never passes an `update_url`

## Problem
The version gate refuses to start with `min_client_version` set unless `update_url` is an http(s) URL
(`src/components/11_http_api/src/version/gate.rs:69`), but `serve` passes `update_url: None`
(`src/server/src/serve/http.rs:51`) and no config key exists for it. So an operator can never raise the minimum client
version (AC-64, FT-P-79 step 3; AZ-3804), and the 426 upgrade path is reachable only in unit tests.

## Outcome
A typed config key for the update URL (validated at start, http(s) only), passed to the gate; the server starts with a
minimum version and that URL; FT-P-79 step 3's server half runs in the web harness
(`src/web/tests/e2e/web-errors.spec.ts`, leftover `2026-11-29_az-3935-not-run-legs.md`).

## Code sections
`src/server/src/serve/http.rs`, `src/shared/config/src/table.rs`, `src/components/11_http_api/src/version/`,
`_docs/02_document/helpers/01_helper_config.md` (or the config reference), `contracts/11_http_api/server_info.md`.

## Acceptance checks
With `min_client_version` above the web build and the URL set, the first call answers 426 with the URL; without the URL
the start is refused with a named key.

## Needs
none (the contract names the URL; check `server_info.md` for its meaning before choosing the key name)

## Constraints
none
