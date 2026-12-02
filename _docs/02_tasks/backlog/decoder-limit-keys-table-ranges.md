---
kind: queue-item
order: 500
source: found in the review of batch 156 (AZ-4431, finding F2)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-02
scanned:
---
# The decoder's zero-limit refusal is a table range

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
