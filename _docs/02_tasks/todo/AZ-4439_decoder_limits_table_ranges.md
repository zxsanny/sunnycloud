# The decoder's zero-limit refusal is a table range

**Task**: AZ-4439_decoder_limits_table_ranges
**Name**: The decoder's zero-limit refusal is a table range
**Description**: The decoder's zero-limit refusal is a table range
**Complexity**: 2 points
**Dependencies**: AZ-4431, AZ-3849
**Component**: sc_config, decoder, worker
**Tracker**: AZ-4439
**Epic**: AZ-3634 (E-09)
**Ref**: backlog `decoder-limit-keys-table-ranges`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `decoder-limit-keys-table-ranges`

## Problem
`check_limits` in `src/decoder/src/config.rs` refuses zero cpu, memory, wall time and max-output limits in every
environment. The keys `photo_cpu`, `photo_memory`, `video_cpu`, `video_memory` and `decoder_max_output_*` have no range
in the config table, and a duration's floor binds in production only, so the check cannot go until the table says "min 1".
The watchdog's `deadline()`/`FAR` fallback stays reachable from a hand-built `LoopConfig` (a public type, tested with
`Duration::MAX`).

## Outcome
Count and size ranges with a floor of 1 for those keys in the table (count and size floors bind in every environment),
`check_limits` removed with its tests moved to the table; `deadline()`/`FAR` removed once `LoopConfig` cannot be built
with an unchecked value, or kept with a one-line reason.

## Code sections
`src/shared/config/src/table.rs`, `src/decoder/src/config.rs`, `src/worker/src/slot_loop/{config,watchdog}.rs`.

## Acceptance checks
`photo_cpu=0` is refused with the key's name in development, test and production by the table error; the decoder has no
limit check of its own.

## Needs
none

## Constraints
none
