# Batch Report

**Batch**: 204 (worktree session "desktop sync")
**Tasks**: AZ-3668_pipeline_desktop_device_login
**Date**: 2026-12-11
**Tracker**: AZ-3668 stays In Progress until the run with the real server
**Last cumulative review**: batches 201 to 203

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3668_pipeline_desktop_device_login | Code done; run with the real server open | `src/desktop/daemon`: new `runtime`, `main`; `auth`, `control`, `feed_loop`, `updater`, `local_index`. `sync-core`: the credential (own commit) | 7 new | 1 open, Low |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 | Pass, by hand with the real binary, no tray and no keyring | index, socket and status within a second; a second daemon ends by itself; SIGTERM gives exit code 0 and removes the socket; a damaged index is set aside |
| AC-2 | Core logic passes with a fake server; NOT-RUN with the real one | `runtime/tests.rs`, `auth/tests`; the 0600 file fallback and its one WARN were seen in the run by hand |
| AC-3 | Core logic passes; NOT-RUN with the real one | `auth/tests` (AZ-3908) |
| AC-4 | Core logic passes; NOT-RUN with the real one | `pairs_run_only_while_the_user_is_signed_in`, `a_logout_without_the_server_deletes_the_token_here_and_says_so` |
| AC-5 | Pass, checked by search | callers: `ipc_schema::dispatch`, `runtime/connector.rs`, `auth/session.rs`, `auth/login.rs`, `auth/credentials.rs`; no token in any answer: `token_never_on_the_wire` |

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_204_loop1_review.md](reviews/batch_204_loop1_review.md)

## Test Suite

- `sunnycloud-daemon`: 386 passed, 0 failed, 6 skipped; 10 runs in a row without a failure. `sync-core`: 217 passed.
- fmt, clippy `-D warnings`, also for the Windows target (type check only; nothing ran on Windows): clean.
- Line coverage: `runtime/account.rs` 87 %. `runtime/mod.rs`, `connector.rs` and `log.rs` have no unit tests: they only put parts together, and the run by hand covers them.
- CI-parity on the whole workspace: deferred, at the latest before DONE.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The container lock is held by the main session (phone tests) | AC-2 to AC-4 | One run by hand for AZ-3668 to AZ-3670 when it is free | clear |
| 2 | A damaged index: the contract says "offer rebuild", and no interface offers it | Component 14, LocalIndexStore | Done by itself, the old file is kept | clear |

## Commit

`[AZ-3668] The daemon runs: sign-in, pairs and feed in one process`

## Next Batch: AZ-3895
