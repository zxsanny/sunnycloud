# Loop 42 smoke

LOCAL_URL: http://localhost:18800 (acceptance stack)
Commit: e77a0e8a

`walk.spec.ts` beside this file does all five checks on an empty acceptance stack: copy it to `tests/e2e/tests/`, run
`bun run test walk` in `tests/e2e`, remove the copy.

- [x] 1 Activity says in words who joined, signed in, made an invite and a public link; the file's name is nowhere
- [x] 2 The filters for person, kind and date narrow the list; "Clear filters" brings it back
- [x] 3 A person's Account page says what administrators see and for how long; the list answers that person 403
- [x] 4 No Delete button for oneself; deleting works only with the whole name typed; the deleted person is out within seconds
- [x] 5 The deletion is in the activity

## Agent walk

5/5 PASS on rig, 2026-12-25, in 4 s, no page error, with the final build. The three screenshots were looked at. Nothing for the operator.

- The api and the worker ran without the systemd sandbox, on 127.0.0.1 only (N29); debug binaries; a throwaway database.
  The stack was removed afterwards.
- Two earlier runs failed on the walk script: an ambiguous label, and it expected a deleted person's page to stop in the
  same moment (the sign-in cache lasts some seconds).

## Gates before the commit (rig, 2026-12-25, all through `scripts/dev/rig-run.sh`)

- `rust-lint.sh`: passed
- Whole workspace with coverage: 4,991 tests, all passed (68 skipped as always); coverage 86.93 %, every critical path above its
  floor. The server took 278 W at most
- Feature legs `vault`, `test-clock`, `test_hold`: passed
- Web: types, lint, build, notices, audit: passed; 1,674 unit tests passed; 28 browser tests: 27 passed, one lost its results
  folder to a second run started beside it and passed 3 of 3 alone
- Repository checks on a clean copy of the sources: audit SQL, database gates, no SQL clock, licence, pinning: passed
- No migration in this loop
