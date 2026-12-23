# Batch Report

**Batch**: 282
**Tasks**: AZ-4725_google_drive_progress_frames (the Google Drive import's progress and skipped files as realtime frames)
**Date**: 2026-12-20

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4725_google_drive_progress_frames | Done (contracts in `4a431368` and this batch) | 58 files | 3 unit tests in 03, 4 PostgreSQL tests, 1 notifier test in 05, 5 frame tests and 2 socket tests in 11, 7 web tests | 1 fixed in review, 2 Low accepted |

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_282_loop10_review.md](reviews/batch_282_loop10_review.md): F1 (Low, the last files of a copy cycle that
ended at its budget waited for the next cycle) fixed in this batch with a test; F2 (one very large file shows no
movement until it is copied) and F3 (`domain.rs` at 498 lines) accepted.

## Test Suite

- `cargo test -p sunnycloud-transfer` on the final code: 300 passed (unit 95: the announcement's fields, no time
  left before a byte or outside the copy, the pace; integration 202 on PostgreSQL with 4 new progress tests: a start
  and each state change with the skipped files, the person's pause, resume and cancel, at most one a second while
  copying with the time left, the end of a copy step that hit the cycle's budget).
- `cargo test -p sunnycloud-http-api`: 616 passed (5 new frame tests on the shared vectors, 2 new socket tests: the
  owner hears its run from `Hello` on, another account's is not pushed). 2 fail, both not this change:
  `auth_before_body` (macOS has no `/proc`, known) and `doctor::a_name_that_does_not_resolve_fails_naming_name_resolution`
  (this Mac's router stopped answering DNS during the run, so the lookup times out instead of failing; it passed in
  batch 281 and the doctor is untouched here).
- `cargo test -p sunnycloud-sync-feed`: 92 passed (1 new: the broadcast notifier, a lag goes on with the newest);
  `hold_exhaustion` fails on macOS only (`/proc/self/statm`), the same kind as `auth_before_body`.
- `cargo test -p sunnycloud-server`: 281 passed; the three `with_no_ca_loadable_*` fail (macOS ignores
  `SSL_CERT_FILE`, known). A first run failed 52 server tests because the Mac's disk had 9.3 GB free, under the blob
  volume's 10 GiB floor: the doctor and `serve` refused to start. Freeing the build's incremental cache (34 GB) fixed
  it (gotcha `mac-disk-floor-fails-every-serve-test.md`).
- `cargo test -p contracts -p sc_config`: 14 and 73 passed (the zero-interval config test includes
  `google_drive_progress_interval`).

CI-parity: PARTIAL (macOS). Run: `cargo fmt --all --check` PASS; clippy of the six changed crates with
`--all-targets -D warnings` (and the macOS-only allow) PASS; `check-migrations` on a fresh database PASS (32 applied,
reverted, re-applied); `check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `check-licence`, `check-pinning`
PASS; no REST route changed (the OpenAPI snapshot and the generated client are untouched); the changed TypeScript files formatted with the pinned prettier 3.9.10 and the project's options. Not run: the
web job (lint, svelte-check, vitest, so the 7 new web tests and the TypeScript side of the shared vectors are not run
yet: the Mac's bun 1.3.14 cannot read the lockfile, gotcha `mac-bun-too-old-for-the-lockfile.md`) and the Linux legs
(workspace clippy, coverage, `audit.sh`). `dev` is not pushed until they are green on Linux.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | A run with many files: reading the first 100 skipped rows every second | AZ-4725 (the first 100 and the count) | A partial index on the skipped rows (`google_drive_run_files_skipped_idx`), so the read is the first 100 index entries (D16) | clear |
| 2 | A socket that falls behind | realtime.md (lag means `Reset` for the feed) | No `Reset`: each frame is the whole picture, the subscription goes on with the newest (D15) | clear |
| 3 | The time left when a cycle starts after a pause or a restart | AZ-4725 (time left) | The pace counts from the moment the job took the run up, so a pause does not slow the estimate; none until a byte was copied (D16) | clear |
| 4 | A copy cycle that ends at its budget, still running | AZ-4725 (at once on a state change) | Its last files are announced at the end of the step, not in the next cycle (review F1) | clear |
| 5 | One file of several GB | AZ-4725 ("about once a second while copying") | No movement until it is copied: `bytes_done` moves per file; accepted (review F2) | clear |
| 6 | "Reconnect needed" in the outcome's list of states | AZ-4725 outcome | `failed` with failure `reconnect_needed`, the REST names, so the page shows it as it shows the REST run | clear |
| 7 | The finish message ("…finished: N files, X GB. M skipped") | AZ-4725 outcome | The page's (AZ-4726): the frame carries the counts and the skipped list it needs | clear |
| 8 | Where the broadcast lives | realtime.md (adapter code in 05) | In 05, as `InProcessThumbNotifier`; 03 has no tokio runtime dependency | clear |

## Commit

`[AZ-4725] Transfer: Google Drive import progress as realtime frames`. Body: one line + `Loop: 10`.

## Next: AZ-4725 to In Testing; then AZ-4726 (the import page).
