# Autodev loop record — loop 6

loop: 6
branch: loop/6-desktop-overloaded-retry-after   # merged into dev by this worktree session at the operator's request
plan_artifact: _docs/02_task_plans/desktop-overloaded-retry-after/problem.md   # short loop: one 2-point queue item, the queue item is the spec
tasks_shipped: [desktop-overloaded-retry-after]
origin: agent
leftovers: []
smoke: NOT RUN (stack steps): the operator asked to commit, merge and push first (2026-12-19); step 1, the sync-core tests, PASS
smoke_artifact: _docs/loops/loop06/smoke06.md
decisions: 503 `overloaded` maps onto the existing `SyncError::RateLimited{retry_after}` instead of a new variant (one "server asks for a wait" error; no new enum case in the phone bindings; the server refuses `overloaded` before it reads the body, so a write is safe to send again). Undo: one wire-table row in `src/sync-core/src/wire_table.rs`.
loop_end_merge: stage+main   # not run here: a worktree close pushes its branch only

Worktree loop beside the main session (AZ-4716, operator's pick of the parallel item). Since AZ-4704 the server
answers a person's 17th write under way with 503 `overloaded` and `Retry-After: 1`; sync-core read that as an
unexpected answer, so a desktop pass ended with a warning and waited its own backoff. Now `overloaded` is a wait like a
429: the request path re-sends the write after `Retry-After` (its own backoff without one), the wait is logged at info,
block PUTs get the server's delay as `Transient{retry_after}`, and the phone apps share the same path.
`sync_api.md` 1.10.0 answers open point 5 for `overloaded`.

Gates: code review (one finding, rustfmt, fixed; two nits kept: the "rate limited" text for an overload, and a pass
that still warns when every retry of a long overload is used up). CI-parity on the branch rebased onto `origin/dev`
X: lint step 8 and the coverage run need the `psql` wrappers and a private
PostgreSQL with `max_connections=400` (gotcha `ci-parity-tools-are-not-on-the-default-path.md`).
