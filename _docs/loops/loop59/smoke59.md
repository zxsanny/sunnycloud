# Loop 59 smoke: Rust 1.100.1

SMOKE: PASS (agent-verified)

Checked on rig, 2026-12-29. No page or API changed.

- [x] no 1.97.1 left in code, CI or scripts; no lint switched off
- [x] lint, audit, licences, pinning; the full run with its coverage limits, measured from an empty folder; the feature legs; the web module
- [x] CI on `dev` (run 52477671569): green, the image builds and the phone app included

The new compiler counts more lines of log calls as not run, which put `problem.rs` under its 90%. The limit stayed: `log_error!` now takes
its values once, so its lines are counted, and the missing test of `holders_offline` was added. `check-coverage.sh` counts as CI does.
The local coverage figures written in loops 54 to 56 (87.02%) included data of older runs; CI measured 87.67% for loop 57.

The first CI run (52474064980) failed in one test of 5,005, `heartbeats_arrive_at_a_third_of_the_lease…`: a heartbeat that had left before
the job ended was counted as one after it. With jobs that end at that moment the old test failed 5 of 1,200 times, the corrected one never.
Not caused by the new Rust.

## For the operator

Nothing here.
