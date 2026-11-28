---
kind: queue-item
order: 500
source: found in the review of batch 143 (AZ-4401, finding 1)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-28
scanned:
---
# Worker timer settings get bounded ranges

## Problem
The supervisor adds configured durations to `Instant`s: `started + self.wall_trip` (wall + `decoder_cancel_grace`) and
`started + self.silence` (`src/worker/src/slot_loop/watchdog.rs:92-93`). tokio's `Instant + Duration` panics on overflow,
and `decoder_cancel_grace`, `decoder_silence_timeout` and the `*_job_timeout` keys have no `.range()` in the config table
(`src/shared/config/src/table.rs:241` and neighbours), so an absurd value (around 1e19 s) would panic the slot task;
`saturating_add` on the durations does not prevent it.

## Outcome
Each of those keys has a documented range and an out-of-range value refuses the start with one message; the watchdog
keeps no arithmetic that can overflow.

## Code sections
`src/shared/config/src/table.rs`, `src/worker/src/slot_loop/watchdog.rs`, `src/worker/src/settings.rs`, the 09 config table in `_docs/02_document/components/09_worker_supervisor/description.md` §6.

## Acceptance checks
A start with `SUNNYCLOUD_DECODER_CANCEL_GRACE` (and each sibling) far above its range is refused with the key's name; the watchdog tests stay green.

## Needs
none

## Constraints
The defaults and the H2 values stay as they are.
