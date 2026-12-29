# Loop 60 smoke: Bun 1.5.0

SMOKE: PASS (agent-verified)

Checked on rig, 2026-12-29. No page or API changed.

- [x] no Bun 1.4.5 left in code, CI or scripts
- [x] the steps of `src/web/ci/web-ci.sh`: lint, types, 1,724 unit and 35 browser tests, build, licences, client drift, audit, 23 tests of the Word engine
- [x] Word files opened, edited and saved in the locked container of the server (gotcha `try-a-new-bun-in-the-locked-word-engine`)
- [x] the types and the audit of `tests/e2e` and of the mock sign-in service, and the image of the latter
- [x] the three workarounds written for 1.4.5 tried without; all still needed: `credentials` of a Request, the `forks` pool, many threads in one process
- [x] CI on `dev` (run 52480288466): green, the image builds included

The full Rust run was not repeated: no Rust test starts Bun; CI runs it.

## For the operator

Nothing here.
