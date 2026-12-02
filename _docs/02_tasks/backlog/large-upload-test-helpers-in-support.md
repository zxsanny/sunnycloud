---
kind: queue-item
order: 600
source: cumulative review of batches 155-157 (C11)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-02
scanned:
---
# The large-upload test helpers live in `pipeline_support`

## Problem
`all_blocks` (three identical bodies), `LANES` (four copies) and `MIB` (three copies) were copied into the four
`pipeline_large_upload*.rs` files and `pipeline_support/scrub.rs`.

## Outcome
`LargeFile::all_blocks()` and one `LANES` in `pipeline_support/large.rs`; the copies removed.

## Code sections
`src/server/tests/pipeline_large_upload*.rs`, `src/server/tests/pipeline_support/{large,scrub}.rs`.

## Acceptance checks
The four large-upload test targets pass unchanged; no copy of the helpers is left.

## Needs
none

## Constraints
none
