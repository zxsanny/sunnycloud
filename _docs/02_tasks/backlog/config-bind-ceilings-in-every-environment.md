---
kind: queue-item
order: 500
source: found in the review of batch 154 (AZ-4424, finding R5)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-01
scanned:
---
# `sc_config` binds duration ceilings in every environment

## Problem
`sc_config` binds duration ranges in production only (`src/shared/config/src/lib.rs`, rule about `development` lifting the
lower bound), so a ceiling that protects the process (a value that overflows `Instant`) is not enforced in `development`
or `test`. AZ-4424 added a second check in `src/worker/src/settings.rs` (`WorkerError::TimerRange`), and 01 identity has
its own `check_ceiling` (`config.rs`, "ceilings bind in every environment"). Three owners of one idea; the error type and
message differ by environment.

## Also (cumulative review C2)
The decoder runner has its own `check_limits`, and the watchdog's `deadline()` with its `FAR` fallback becomes unreachable once the start check binds; remove both with the owner change.

## Outcome
The table marks a range's ceiling as binding in every environment (the floor stays production-only); the worker's own
ceiling check and 01's `check_ceiling` are removed in favour of it, with the tests of both kept.

## Code sections
`src/shared/config/src/{lib,bind,table}.rs`, `src/worker/src/{settings,error}.rs`, `src/components/01_identity/src/config.rs`,
the config docs (`01_helper_config.md`, 09 and 01 descriptions).

## Acceptance checks
An absurd timer value is refused with the key's name in `development`, `test` and `production` by the same error; the
worker has no ceiling code of its own.

## Needs
none

## Constraints
The documented rule that `development` lifts the lower bounds stays true.
