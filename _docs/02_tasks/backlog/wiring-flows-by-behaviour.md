---
kind: queue-item
order: 500
source: batch 159 (AZ-4451 report, review F8)
origin: agent
severity: low
depends_on: []
status: done
blocked_on:
created: 2026-12-02
scanned:
---
# `wiring_flows.rs` and the two kept scrub rows stop matching source text

Status: closed. Commit b9f6321 (AZ-4466) deleted `src/server/tests/wiring_flows.rs` (`pipeline_support/wiring.rs` and the two scrub rows are gone too); its flows are proved by behaviour in the pipeline and component tests (`_docs/02_document/tests/gap-decisions.md`, the `wiring_flows` row).

## Problem
`src/server/tests/wiring_flows.rs` (its own `missing_callers` use, lines about 243-299: first run, sign-in, share links, deletion, media)
still pins production source text, and `pipeline_scrub.rs` keeps two rows (`server/src/root/storage.rs` for the activity gauge binding and
`04_blobstore/src/writer/mod.rs` for `ActivityGauge::enter`) because the harness has no hook that stalls `write_block` inside the binary.
A rename in those files breaks a test without a behaviour change.

## Outcome
Each row of `wiring_flows.rs` is proven by a behaviour test (or the row is deleted with the test that already proves it named); the
scrub writer-gauge row is replaced by a behaviour test once a stall hook for `write_block`/`await_durable` exists (like the worker-hold
hook), or accepted in writing. `pipeline_support/wiring.rs` is removed when no test uses it.

## Code sections
`src/server/tests/wiring_flows.rs`, `src/server/tests/pipeline_scrub.rs`, `src/server/tests/pipeline_support/wiring.rs`.

## Acceptance checks
Renaming a binding in `root/*.rs` does not break any test; a missing wiring still does.

## Needs
none

## Constraints
No test is deleted without a behaviour test covering the same binding.
