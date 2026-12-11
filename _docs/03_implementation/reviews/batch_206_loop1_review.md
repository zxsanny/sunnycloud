# Code Review Report
**Batch**: AZ-3669, AZ-3670 | **Date**: 2026-12-11 | **Verdict**: PASS_WITH_WARNINGS

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | High (fixed) | Bug | `control/mod.rs`, `resolve_hold` | The user's decision about a mass delete could get lost, and the same deletes were held again |
| 2 | High (fixed) | Bug | `change_applier/mod.rs`, `apply`; `feed_loop/pairs.rs` | A run used up the confirmed deletes without doing them, or did not see them |
| 3 | Medium (fixed) | Test | `control/tests/mod.rs` | A test moved files to the real trash of the user who runs it |
| 4 | Medium (fixed) | Test | `runtime/tests.rs` | Nothing failed when a pair started without putting an unfinished download right first |
| 5 | Medium (fixed) | Bug | `pair_worker/deletes.rs`, `send_deletes` | Deletes the user had just taken back could be held again |
| 6 | Low | Bug | `pair_worker/deletes.rs` | A delete pass that begins at the very moment a hold is confirmed can show the question once more; the confirmed deletes still go |

### Finding Details
**F1**: the pair was made active before the worker and the applier had the decision. The feed and the watcher wake at that moment, find the deletes and hold them again. Now the decision is passed on first (`DeleteGuard::resolve`, then `end_hold`). The same holds for "restore".

**F2**: the list of confirmed deletes was copied before the pair was opened and emptied after every run, also one that did nothing because the pair was held. Now it is read after the pair was seen active, and only the run that did them takes them out. Test: `deletes_of_another_device_go_on_here_after_the_confirmation`.

**F3**: the tests with the real disk have a trash in their own folder now. The 4001 entries of these tests in the trash of `/tmp` were removed; nothing else was there.

**F5**: the worker looked at what is gone, and asked the guard and marked the entries afterwards. A restore in between was written over. The three are one step for the change applier now (the lock both use). No test can force that moment; the evidence is the repeated run below.

**F6**: not seen in any run. Nothing is deleted without a decision.

Repeated runs with 60 processes at once, of the two tests that resolve a hold: before the fixes about 4 % lost the decision on remote deletes and 4 of 2500 the one on local deletes; after them 0 of 900 and 0 of 3500.

Rules taken out one at a time, and a test failed each time: recover before the start, the look after a pause, the stop of the calls at a pause, passing on remote deletes, the order of a hold's end, keeping the confirmation in a held run, emptying it after its run. Taken out without a failing test, because a second rule does the same: the first value of "may run" for a paused pair (the worker and the applier read the state themselves), "may run" at a stop (the dropped sender ends the calls).
