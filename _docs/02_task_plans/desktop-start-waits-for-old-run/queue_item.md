---
kind: queue-item
order: 10
source: CI of Dependabot PR 19 (2026-12-28) and a repeat on rig (2026-12-29)
origin: agent
severity: low
depends_on: []
status: claimed
loop: 57
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-29
---
# A desktop pair that starts again waits for the download of its last run

## Problem
`runtime::tests::a_download_cut_off_by_a_stop_is_never_a_delete_on_the_server` fails about once in 400 runs with "not deleted there".
Looked like a file deleted on the server after a cut-off download. Causes found:

1. The test stops the pair, then writes a half-done download into the index while a pass of the first run still works in its own thread.
   That pass finishes the row, so the clean-up has nothing to undo. A real stop ends the whole process, so this order was not found
   outside the test.
2. `change_applier/start.rs` `recover` settles unfinished writes without the lock that covers the entry and the name of a file. A pair
   that starts again inside a running daemon can so undo the entry of a download that gets its name at that moment. From the code, the
   worst result is a file sent once more; not seen in a run.

## Outcome
The clean-up takes the lock, and the test waits for the end of the first run.

## Code sections
`src/desktop/daemon/src/change_applier/start.rs`, `change_applier/tests/stops.rs`, `pairs/mod.rs` (test helper `ended`),
`runtime/tests.rs`.

## Acceptance checks
1. A new test for the lock fails without the fix and passes with it.
2. The unsteady test, repeated some thousand times beside itself, does not fail.
3. Lint, the full Rust run, the feature legs and CI are green.

## Needs
none
