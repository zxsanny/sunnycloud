---
kind: queue-item
order: 500
source: loop 4 (AZ-4704) code review, pre-existing finding; spec `### Excluded`
origin: agent
severity: low
depends_on: []
status: claimed
loop: 6
tracker: AZ-4716
branch: loop/6-desktop-overloaded-retry-after
created: 2026-12-18
---
# Desktop sync waits for the server's Retry-After when a write is refused as overloaded

## Problem
Since AZ-4704 the server refuses a person's 17th write under way with 503 `overloaded` and `Retry-After: 1`. The
desktop (sync-core) maps `overloaded` to an unexpected error (`src/sync-core/src/wire_table.rs:104`): the pass ends with
a warning and the pair retries after its own backoff instead of the second the server asked for. `sync_api.md` open
point 5 already says that 500 and 503 outside block PUTs are not specified. In normal use the desktop sends one write
per folder pair, so a refusal needs many pairs and other clients at once (AZ-4704 AC-6).

## Outcome
`overloaded` is a retryable error in sync-core that carries the server's `retry_after` (the way `RateLimited` does in
`src/sync-core/src/error.rs:37`), the pass retries that write after the delay without a warning, and `sync_api.md` open
point 5 is answered for `overloaded`.

## Code sections
`src/sync-core/src/wire_table.rs`, `src/sync-core/src/error.rs`, the pass that runs tree writes and commits,
`_docs/02_document/contracts/*/sync_api.md` (open point 5).

## Acceptance checks
A write answered 503 `overloaded` with `Retry-After: 1` is retried once after about a second and then succeeds; no
warning is shown; a 503 without `Retry-After` uses the pair's own backoff.

## Needs
none

## Constraints
Business logic only (sync-core error mapping and retry); no new test harness.
