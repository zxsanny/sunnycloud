# Loop 55 smoke: rusqlite 0.43

SMOKE: PASS (agent-verified)

Checked on rig, 2026-12-29. No page or API changed.

- [x] databases with the schemas of the desktop index and the phone backup, written by 0.41.1 and left open without a close, open under 0.43.0 with all 20,000 rows; `integrity_check` ok, schema version kept
- [x] lint, audit, licences, pinning; 5,003 of 5,003 tests; the feature legs as in CI (14, 21 and 8 tests), and in full (301, 310 and 8) together with loop 56
- [x] CI on `dev` (run 52455186198): 27 of 27 jobs, the phone app's jobs included

## For the operator

Nothing here.
