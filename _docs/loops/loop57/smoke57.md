# Loop 57 smoke: a desktop pair that starts again waits for its last run

SMOKE: PASS (agent-verified)

Checked on rig, 2026-12-29. Nothing on a screen changed.

- [x] the new test `a_start_waits_for_a_download_that_gets_its_name_at_that_moment` fails without the lock and passes with it
- [x] `a_download_cut_off_by_a_stop_is_never_a_delete_on_the_server`: 5 failures in 1,784 runs before, 0 in 4,476 runs after
- [x] lint, audit, pinning; the full run with its coverage limits; the feature legs
- [x] CI on `dev` (run 52463366907): green

The first full run had 2 failures of 5,004: photo tests of the decoder that ran out of time beside other jobs (hygiene entry 3). The
repeat on a calm server passed in full.

## For the operator

Nothing here.
