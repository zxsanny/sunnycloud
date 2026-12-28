# Loop 50 smoke: the build cache trial

SMOKE: PASS (agent-verified)

No product code changed (tests, their order, a CI job and documents), so there is nothing to start. Checked on rig, 2026-12-28:

- [x] the 12 everyday versions pass; the 13 full sizes pass through `scripts/ci/full-size-tests.sh`
- [x] a full run with the short versions passes: 5,003 tests in 251.6 s (347.2 s before)
- [x] the trial worktrees and the nightly toolchain are removed; the build settings are those of before

## For the operator

Nothing here.
