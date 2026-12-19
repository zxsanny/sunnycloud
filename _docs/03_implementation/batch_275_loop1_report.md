# Batch Report

**Batch**: 275 (loop 1, `dev`)
**Tasks**: AZ-4715 web sign-in without storage (queue item `web-sign-in-without-storage.md`), plus the repair of CI on `dev`
**Date**: 2026-12-19
**Tracker**: AZ-4715 → In Testing (after the commit)
**Last cumulative review**: `cumulative_review_batches_271-274_loop1_report.md` (batch 275 since)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4715 web sign-in without storage | Done | `appSignIn.ts`, `AppSignInPage.svelte`, `render-hostile.spec.ts` | 4 new unit tests (`AppSignIn.test.ts` › a browser that blocks storage); web 106 files, 1291 tests | Browser suites: see Test Suite |
| CI repair (`dev` red since 2026-12-18) | Done | `FilesPage.vault.test.ts`, `serve_start.rs` | 3 new serve start tests | None open |

What changed:
- A browser that blocks `sessionStorage` (it throws on every touch) gets the sign-in options again. Keeping, reading and
  forgetting the phone app's attempt each catch the storage error, log it and go on (the rule `theme.svelte.ts` follows).
- The phone's sign-in page (`/app/sign-in`) in such a browser says "This browser does not let the page remember the
  sign-in", with what to do, and starts no sign-in: the return page could not hand the result back to the app.
- The return page with no kept attempt shows "This sign-in has ended." as before; a malformed stored attempt counts as none.
- FT-P-39 (`render-hostile.spec.ts`) now checks what the app does since AZ-4633: an MP4 opens as a player whose poster is
  the server-made frame and whose source is the transcode or content URL.
- CI `web` job: the AZ-4713 share test (batch 274) left a `GET /api/v1/people` unplanned, an unhandled rejection that made
  `bun run test` exit 1 with every test passing. The test now answers that request.
- CI `coverage` job: `server/src/serve/start.rs` had fallen to 87.96 % (critical path, floor 90 %) after batch 260 added the
  rotation gate and the start-time replication sweep without tests. Three new tests against the real `serve` binary:
  a data server that has not confirmed the current key refuses the start and names `key-gate-override`; a failed
  replication sweep is logged (`replication_sweep_failed`) and the start goes on; a damaged `.epoch` marker refuses the
  start at the rotation gate. Measured with the CI's line count: 176 / 191 = 92.1 %.

AC coverage (AZ-4715):

| Check | Test |
|-------|------|
| A unit test in which touching `sessionStorage` throws: the sign-in options appear | `AppSignIn.test.ts` › a browser that blocks storage › shows the web sign-in options at /login, and with an error in the address |
| The phone's attempt is not kept and the page says so | `AppSignIn.test.ts` › … › the phone page shows the notice, no provider buttons, no sign-in call |
| The video test checks what the app does today | `render-hostile.spec.ts` FT-P-39 (browser suite) |
| `tests/run.sh --profile web` ends with 0 failures | see Test Suite |

## Code Review Verdict: PASS

No findings. Storage errors are logged, not swallowed; only `SyntaxError` of the stored JSON is taken as "no attempt".

## Test Suite

CI-parity: PASS.
- `scripts/ci/rust-lint.sh`: PASS (fmt, clippy legs, roles and migrations, sqlx offline data).
- `check-pinning.sh`, `check-licence.sh`, `check-db-gates.sh`, `check-audit-sql.sh`: PASS. `check-no-sql-now.sh`: failed on
  this batch's own new test (`now()` in a fixture insert), fixed with a fixed timestamp, then PASS.
- `cargo test -p sunnycloud-server --features vault --tests`, `--features test-clock --tests`,
  `-p sunnycloud-http-api --features test-clock --lib test_hold`: PASS.
- `scripts/ci/check-coverage.sh`: 4584 tests, 4575 passed, 9 failed with "sorry, too many clients already" (the dev
  database's 100 connections, shared with the worktree sessions of loops 6–8). The 9 rerun with `-j 2`: 9 passed. Gate on
  that run's data: PASS; `server/src/serve/start.rs` 90.40 % (179 / 198) by the gate's count.
- Web: `bun run lint`, `bun run typecheck` (0 errors, 0 warnings), `bun run test` (106 files, 1291 tests, exit 0),
  `bun run test:ui` (9 of 9): PASS.
- Whole-stack browser suites `tests/run.sh --profile web` (Chromium, Firefox):
  - before the spec updates: 128 passed, 27 failed, 6 skipped. The failing specs still clicked name buttons and read `list` roles that the file-manager Files page (AZ-4701) replaced, and seeded 32 writes at once against the 16-writes cap (AZ-4704).
  - after them: 154 passed, 1 failed, 6 skipped. The failure was a race in the Firefox heap helper (it read Firefox's `incomplete-…` report file just as Firefox renamed it); fixed in `harness/heap.ts`, then 3/3 passes of that test alone.
  - final full run (dev a0e916ad): 155 passed, 0 failed, 6 skipped, exit code 0 (13.0 min). AZ-4715 → In Testing (read back).

## Discovered during implementation

| Spec ref | What | Proposed handling | Clarity |
|----------|------|-------------------|---------|
| CI on `dev` | Red since 2026-12-18 09:31 (web and coverage jobs) and nobody noticed for a day: batch 274 pushed without the local coverage leg. | Fixed here; friction note written. | clear |
| `serve` start, damaged `.epoch` | The refusal reads "rotation gate check failed: database epoch not read" although the database is fine and the marker file is damaged: the gate reads the marker first. | Wording only; left as is (the start is refused, which is right). | clear |
| D57 second opinion, `b_security.md` F32 | Android blocks screen pictures only while the recovery key is shown, not on the open vault's names. | Queue item `android-vault-screens-no-pictures.md` (order 520). | clear |
