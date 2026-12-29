# Loop 56 smoke: maxminddb 0.33

SMOKE: PASS (agent-verified)

Checked on rig, 2026-12-29. No page or API changed.

- [x] the place of an address is read from a real database file (`01_identity/tests/geoip.rs`, part of the full run)
- [x] lint, audit, licences, pinning; 5,003 of 5,003 tests, coverage 87.02 %; the feature legs 301, 310 and 8 tests
- [x] CI on `dev` (run 52459444452): green

A first full run beside jobs of other projects had 2 failures on time limits (photos of the decoder, four downloads at once); neither
program contains maxminddb, and the repeat on a calm server passed in full.

## For the operator

Nothing here.
