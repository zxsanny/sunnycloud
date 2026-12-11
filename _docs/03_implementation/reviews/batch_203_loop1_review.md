# Code Review Report
**Batch**: AZ-3917 | **Date**: 2026-12-11 | **Verdict**: PASS_WITH_WARNINGS

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | High (fixed) | Bug | `local_index/migrations/0001_init.sql`, `pair` | A new pair could get the id of a removed one |
| 2 | High (fixed) | Bug | `auth/session.rs`, `save` | A sign-out could lose the race against a token that was just being stored |
| 3 | Medium (fixed) | Bug | `pair_worker/worker.rs`, `unfinished` | After a restart the worker sent changed files that the rules exclude now |
| 4 | Medium (fixed) | Maintainability | `pairs/mod.rs` | Resume, the end of a hold and a root that is back were three ways to the same rescan |
| 5 | Low | Spec-Gap | `control/mod.rs` | Two slow calls that wait for each other can take longer than 5 s |
| 6 | Low | Spec-Gap | `first_sync` | A pair whose server folder is gone does not sync and says nothing |

### Finding Details
**F1**: SQLite gives the highest free id again. Work of the removed pair that was still ending would have written its entries into the new pair, and the next scan would have read them as deleted files. The table now uses `AUTOINCREMENT`; a test checks it.

**F2**: the token is written on a thread of its own, which goes on after the attempt was ended. Writing and deleting now take turns. This also keeps a token of the old server from going to a new one when the address changes.

**F3**: the rules are applied to what was left over, too.

**F4**: a pair follows its stored state; `pause` and `resume` only store it.

**F5, F6**: in the spec under "Left open".

Safety rules were taken out one at a time, and a test failed each time: the end of calls at a pause, the rescan after a pause, the merge kind after new rules, the end of a sign-in when the address changes.
