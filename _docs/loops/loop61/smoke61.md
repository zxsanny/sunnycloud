# Loop 61 smoke: blake3 1.8.9, maxminddb 0.34.1, photo tests of the decoder

SMOKE: PASS (agent-verified)

Checked on rig, 2026-12-29, at commit e9d324ec. No page or API changed.

- [x] the server program contains `blake3` 1.8.9 and `maxminddb` 0.34.1; `--help` lists its commands, an unknown command ends with 3
- [x] hashes are the same as before: the fixed vectors of files, keys and the vault (`sc_ids`, `sync-core-proto`, `vault-core` native and WASM)
- [x] the place of an address is read from a real database file (`01_identity/tests/geoip.rs`)
- [x] lint, audit, licences, pinning; 5,005 of 5,005 tests, coverage 86.97 %; the feature legs 301, 310 and 8 tests
- [x] the photo tests passed ten times in a row beside 16 busy loops under the power guard
- [x] CI on `dev` (run 52507297236): 27 of 27 jobs, the images and the decoder suite included

Coverage was measured in an empty folder. The first run in the shared folder said 75 %, which counts old test programs
(gotcha `old-test-programs-lower-the-local-coverage.md`).
Not shown: that the old limit of 20 s fails under this same load. The failures it caused were in loops 56 and 57.

## For the operator

Nothing here.
