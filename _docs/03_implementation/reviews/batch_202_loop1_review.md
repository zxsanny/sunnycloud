# Code Review Report
**Batch**: AZ-3904 | **Date**: 2026-12-11 | **Verdict**: PASS_WITH_WARNINGS

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | Medium (fixed) | Maintainability | `feed_loop/mod.rs`, `serve` | One function of 100 lines |
| 2 | Medium (fixed) | Bug | `feed_loop/tests/feed.rs` | The test of a file sent during a run passed without the rule it is about |
| 3 | Low | Performance | `local_index/kept.rs`, `take_rows` | Every pair stores every row of the account |

### Finding Details
**F1**: split into `serve`, `take` and `recover`.

**F2**: without the rule the old version is put in place and replaced again by a second download, so the end is the same. The test now counts the downloads. Both rules of the overlap (`PairLink::poll_starts`, `finish_rows` with `read_to`) were taken out once each, and a test failed each time.

**F3**: known from AZ-3905 (decision D23). Rows about nodes a pair does not know are finished by its next run.
