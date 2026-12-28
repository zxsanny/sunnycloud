# Loop 53 smoke: three small dependency updates

SMOKE: PASS (agent-verified)

Checked on rig, 2026-12-29, at commit 6ad57624. No page or API changed.

- [x] `sunnycloud --help` lists its commands; an unknown command and an unknown option are refused with exit code 3
- [x] no old version or digest of the three is left in the code
- [x] lint, audit, licences, pinning; 5,003 of 5,003 tests, coverage 87.01 %; the feature legs 301, 310 and 8 tests
- [x] CI on `dev` (run 52400716893): 27 of 27 jobs, the api, worker and decoder images and the decoder suite included

## For the operator

Nothing here.
