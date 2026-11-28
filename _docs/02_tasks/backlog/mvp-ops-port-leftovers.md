---
kind: queue-item
order: 500
source: found in the cumulative review of batches 140-142 (findings 4 and 6)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-28
scanned:
---
# The MVP ops-port move to 9091 reaches the healthcheck command and the probe URLs

## Problem
Commit `0ebc623` moved the MVP api's ops listener to `127.0.0.1:9091`, because 9090 belongs to another project on
zxstation. `sunnycloud healthcheck` is still hard-wired to `127.0.0.1:9090` (`src/server/src/healthcheck.rs:15`,
`dispatch.rs:38`), so `scripts/dev/mvp-cli.sh healthcheck` answers healthy from the other project's listener while the
api is down (the false-healthy symptom of gotcha `mvp-ops-port-9090-is-taken-on-zxstation`). Separately, the MVP scripts
build probe URLs straight from listen addresses (`scripts/dev/mvp-up.sh:83-84`, `mvp-status.sh:42-43`); the worker
accepts the `:port` form and defaults to `:9090` (`src/worker/src/settings.rs:28-37`, `src/shared/config/src/table.rs:246`),
which gives `http://:9092/readyz`.

## Outcome
`healthcheck` probes the configured ops address (contract open point 12, `operator_command_surface.md:157`); the MVP
scripts turn an empty or `0.0.0.0` host into `127.0.0.1` before probing.

## Code sections
`src/server/src/healthcheck.rs`, `src/server/src/dispatch.rs`, `scripts/dev/mvp-lib.sh`, `mvp-up.sh`, `mvp-status.sh`,
`_docs/02_document/contracts/12_operator_cli/operator_command_surface.md`, the gotcha file.

## Acceptance checks
With the ops listener on 9091 and another listener answering on 9090, `sunnycloud healthcheck` fails while the api is
down and passes when it is up; a worker ops address of `:9092` is probed at `127.0.0.1:9092`.

## Needs
none

## Constraints
Do not change the live MVP's ports.
