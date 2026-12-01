# Worker timer settings get bounded ranges

**Task**: AZ-4424_worker_timer_config_ranges
**Name**: Worker timer settings get bounded ranges
**Description**: Each worker timer key has a documented range; the watchdog cannot overflow
**Complexity**: 2 points
**Dependencies**: AZ-4401, AZ-3763
**Component**: 09 worker supervisor (config)
**Tracker**: AZ-4424
**Epic**: AZ-3639
**Ref**: backlog `worker-timer-config-ranges`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `worker-timer-config-ranges`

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
