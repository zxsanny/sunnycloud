---
loop: 6
branch: loop/6-desktop-overloaded-retry-after
tracker: AZ-4716
---
# Problem: desktop sync waits for the server's Retry-After on 503 overloaded (AZ-4716)

Seeded from `queue_item.md` (loop 4, AZ-4704 review). Short loop (`worktree-isolation.md` §Short loop): one component
(sync-core), 2 points, no new persistent data, service or API; the queue item is the spec.

- **Problem**: `overloaded` (503, `Retry-After: 1`, AZ-4704) maps to an unexpected error in sync-core; the pass ends with
  a warning and the pair waits for its own backoff.
- **Outcome**: `overloaded` is retryable and carries `retry_after` like `RateLimited`; the write is retried after the
  delay without a warning; `sync_api.md` open point 5 answered for `overloaded`.
- **Code sections**: `src/sync-core/src/wire_table.rs`, `src/sync-core/src/error.rs`, the pass that runs tree writes and
  commits, `_docs/02_document/contracts/*/sync_api.md`.
- **Acceptance checks**: AC-1 a write answered 503 `overloaded` + `Retry-After: 1` is retried once after about a second
  and succeeds, no warning; AC-2 a 503 `overloaded` without `Retry-After` uses the pair's own backoff.
- **Needs**: none. **Constraints**: business logic only; no new test harness.
