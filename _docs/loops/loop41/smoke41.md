# Loop 41 smoke

LOCAL_URL: http://localhost:18800 (acceptance stack)
Commit: 0e09da21

`walk.spec.ts` beside this file does all five checks. Its first lines name the settings the stack needs (a check every
10 seconds). Start the acceptance stack with them, copy the file to `tests/e2e/tests/`, run `bun run test walk` in
`tests/e2e`, remove the copy. The company is the mock provider, not Google.

- [x] 1 The admin page says "Confirmed" for Bob, and Bob stays signed in through several checks
- [x] 2 The company removes Bob: Bob is signed out by itself and sees the sign-in page; Alice stays in
- [x] 3 The admin page says "Refused by the provider"; the account is active; Bob's public link still opens
- [x] 4 "Let back in" clears the refusal; Bob signs in again once the company has them back
- [x] 5 The provider hangs for 25 seconds: nobody is signed out

## Agent walk

5/5 PASS on rig, 2026-12-25, in 55 s, no page error. Bob was signed out 6 s after the removal (the check ran every 10 s).
Both screenshots were looked at. Nothing for the operator here; the check against the real Google is N30.

- The api and the worker ran without the systemd sandbox, on 127.0.0.1 only (N29); debug binaries; a throwaway database.
  The stack was removed afterwards.
- The first run failed on the walk script: it made a download link of a folder, which the server refuses.

## Gates before the commit (rig, 2026-12-25, at most 24 threads)

CI-parity: PASS, after repeats.
- `rust-lint.sh`: passed
- Whole workspace with coverage: 4,982 tests, 4,959 passed, 23 failed. One was real: the two new settings were missing in
  the server's list of settings (`command_config.rs`), fixed. The other 22: 13 could not reach
  the test database in 5 s, 7 could not reach their own fake server, 1 race test saw no race, 1 connection was still closing.
  The disk of rig was saturated by this run and by image builds of other projects. All of them passed 5 of 5 repeats
  against a database in memory
- Coverage 86.89 %, every critical path above its floor. The figure comes from the run with the 23 failures
- Feature legs: `vault` and `test_hold` passed; `test-clock` failed on the same database timeouts and passed on the database
  in memory
- Migration: 47 applied, reverted, applied again
- Web: types, lint, build, notices, audit, generated client: passed. Unit tests: 1,652 of 1,653, one timeout under load in
  `linkTransfer.test.ts`, 10 of 10 repeats passed. 28 browser tests passed. After the last small change of the user row only
  types, lint, build and the 55 tests of the admin page ran again
- Mock provider: 24 tests
