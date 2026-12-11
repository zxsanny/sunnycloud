# Cumulative Review — batches 204 to 206 (loop 1, worktree session "desktop sync")

**Date**: 2026-12-11
**Range**: `f423a4c..feb7829` (batch 204 AZ-3668 `971974b` with the sync-core commit `a293e1f`, 205 AZ-3895 to AZ-3900 `a5012d3`, 206 AZ-3669 and AZ-3670 `feb7829`)
**Verdict**: PASS_WITH_WARNINGS

Each batch had its own review. This pass looks across them.

## Cross-batch checks

| Check | Result |
|---|---|
| Dependencies between the modules of the daemon | No cycle; `runtime` is on top and nothing uses it |
| Window and daemon | They share `ipc_schema` only; no type changed in these batches |
| Daemon, worker and applier agree on a hold | One order everywhere since batch 206: read what is held, pass it on, end the hold |
| One owner of the token | `Session`; `set_server` goes through it too |
| Shared code | `sync-core`: one commit (`a293e1f`) with its contract. Workspace files: `Cargo.toml`, `Cargo.lock`, `deny.toml`, all for the window |
| File length, `unwrap` in production code, layering rules | Clean |
| Line coverage of the daemon | 85 %; what has none only puts parts together or talks to the system |

## Findings

| # | Sev | Category | Location | Finding | Outcome |
|---|---|---|---|---|---|
| 1 | Low | Performance | `control/mod.rs`, `resolve_hold`; the window's 5 s limit for an answer | "Restore" answers when it is done now. 50 000 files took 3.6 s in a debug build on a busy machine | Kept: far below the limit in a release build, and a later status event shows the result also after a limit |

## Carried forward

The run with the real server for AZ-3668 to AZ-3670; a pair whose server folder is gone (batch 203); the checks of the whole workspace before DONE.
