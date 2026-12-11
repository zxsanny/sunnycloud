# Cumulative Review — batches 201 to 203 (loop 1, worktree session "desktop sync")

**Date**: 2026-12-11
**Range**: `c606c5a..f408769` (batch 201 AZ-3906 `4de8af7`, 202 AZ-3904 `c99daf6`, 203 AZ-3917 `f408769`, with `2e167c6` and the sync-core commit `9dd86c9`)
**Verdict**: PASS_WITH_WARNINGS (after fixes)

Each batch had its own review. This pass looks across them.

## Cross-batch checks

| Check | Result |
|---|---|
| Dependencies between the modules of the daemon | No cycle. From the bottom: `platform_fs`, `local_index`, `delete_guard`, `local_changes`, `pair_worker`, `change_applier`, `first_sync`, `feed_loop`, `pairs`, `control`. `ipc` and `tray` know only the trait |
| Nothing is sent or applied while a merge is owed | One place decides (`Pass::open` of worker and applier); new rules owe a merge through the same column, and never turn a `KeepAll` into a merge that deletes |
| One owner of the pair state | Only `DeleteGuard` writes it, pause and resume too |
| One owner of the token | `Session` writes and deletes it, one at a time |
| Stop at any moment | A call to the server ends with `Cancelled`, which every caller already handled as an ordinary error; a stopped pair and its next start share one `PairLink`, so their passes never overlap |
| Interface to 15 | `ipc_schema` got `list_problems` and its types only (D30) |
| Shared code | `sync-core` changed in one commit (`set_pace`), with its contract |

## Findings

| # | Sev | Category | Location | Finding | Outcome |
|---|---|---|---|---|---|
| 1 | Low | Duplication | `feed_loop/pairs.rs`, `pairs/mod.rs`, `control/server.rs`, `control/status.rs` | The same lock helper four times | **Fixed**: `locked.rs` |
| 2 | Medium | Maintainability | `platform_fs/fake/mod.rs` | 501 lines, over the cap | **Fixed**: the disk's properties moved to `fake/files.rs` |
| 3 | Low | Performance | `pairs/mod.rs`, `follow_state` | Every write to the index makes every pair read its row again | Kept: one read by primary key, and writes that come meanwhile become one |

## Carried forward

A pair whose server folder is gone (batch 203, item 3); legs with the real server (AZ-3668 to AZ-3670); the checks of the whole workspace before DONE.
