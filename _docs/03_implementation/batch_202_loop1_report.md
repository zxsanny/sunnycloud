# Batch Report

**Batch**: 202 (worktree session "desktop sync")
**Tasks**: AZ-3904_feed_loop
**Date**: 2026-12-11
**Tracker**: AZ-3904 → In Testing (read back)
**Last cumulative review**: none yet in this worktree; due after batch 203

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3904_feed_loop | Done; legs with the real server NOT-RUN | `src/desktop/daemon`: new `feed_loop`; `PairLink::start_run`; `finish_rows` and `keep_listing` know how far the feed was read | 15 new | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1, AC-2 | Pass (fake server) | `every_row_reaches_the_pairs_it_belongs_to_with_one_poll_and_one_cursor` |
| AC-3, AC-4 | Pass (fake server) | `a_daemon_killed_between_two_pages_goes_on_where_it_was`; the cases inside one run are the stop tests of AZ-3905 |
| AC-5 | Pass, wording changed | `feed_loop/tests/resync.rs`, five tests. The new cursor is stored together with the merges that are owed, not after them: a pair that is paused cannot be merged, and it would have held the cursor of the whole account |
| AC-6 | Pass | `a_revoked_token_ends_the_loop_and_keeps_the_pairs`, `a_revoked_token_met_by_a_download_ends_the_loop_too` |

IT-14-6, IT-14-13 and IT-14-21 with the real server: NOT-RUN, AZ-3670.

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_202_loop1_review.md](reviews/batch_202_loop1_review.md)

## Test Suite

- `sunnycloud-daemon`: 344 passed, 0 failed, 6 skipped. Line coverage of `feed_loop` 92.7 to 96.1 %, except `server.rs` (the two calls of sync-core, covered with the real server).
- fmt and clippy `-D warnings`: clean.
- CI-parity on the whole workspace: deferred, the machine is busy with the phone tests of the main session. At the latest before DONE.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | With "storing and applying never overlap" the first download of a large pair would have held up every other change for hours | "Feed rows reach the applier without waiting" | The feed is read on while the runs are going; two rules keep that safe, both with a test | clear |
| 2 | `desktop.longpoll_wait` would be a second key for what `sync.longpoll_wait` already is | Outcome | Not added; `Limits::longpoll_wait` is used | clear |
| 3 | A folder deleted and revived elsewhere between two polls: files that were not revived with it stay on this computer | `change-feed.md` | Nothing is lost. The server's feed would have to say it (E-22) | clear |

## Commit

`[AZ-3904] One feed loop for all pairs of the account`

## Next Batch: AZ-3917
