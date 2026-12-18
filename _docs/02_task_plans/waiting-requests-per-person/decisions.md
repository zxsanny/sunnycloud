# Decisions — loop 4, waiting-requests-per-person

## WR-1 How one person's writes are bounded

**Label:** needs attention (a wrong number is an outage for someone: too low refuses a person's own legitimate
writes, too high leaves the pool open to one person). Second opinion: run 2026-12-18 (fresh Opus agent, read-only).

**Evidence**
- Account lock: `src/shared/db/src/tx.rs:95-104`; callers in 02 (`publish.rs`, `restore.rs`, `service.rs:183`,
  `shared.rs:89`), 03 (`reaper.rs:46`, `resume.rs:79`), 06 (`members.rs:139,350`), 20 (`service.rs:119`).
- Pool and statement time: `src/shared/config/src/table.rs:107,110` (`db_pool_max` 50, `db_statement_timeout` 30 s).
- Existing per-account counters: `src/components/03_transfer/src/caps.rs` (blocks + staged, 503 `overloaded`),
  `src/components/11_http_api/src/realtime/cap.rs` (WebSockets, 429).
- Route layering: `src/components/11_http_api/src/registry/mount.rs:58-91`; `state_changing`: `registry/spec.rs:118,146`;
  documented errors: `registry/document.rs:170-200`.
- Overload answer: `_docs/02_document/contracts/shared_error/sc_error.md:54`, `contracts/03_transfer/client_protocol.md:42`.
- Clients: desktop one worker per folder pair, writes one at a time; an `overloaded` tree write ends the pass and is
  tried again after the worker's backoff (`src/desktop/daemon/src/pair_worker/outcome.rs:30-40`, `worker.rs:285-290`;
  `src/sync-core/src/wire_table.rs:104` maps it to `Unexpected`). Web: staged batch commit and at most one large file
  at once (`src/web/src/lib/transfer/jobs.ts:124-130`), batch commit retried 3 times 1 s apart.
- Not verified: Android and iOS apps' reaction to a 503 on a write.

**Agreed mechanism (session and second opinion, same behaviour):**
- Counted in 11 as a per-account counter, after auth and before the handler, so a refused request takes no database
  connection and reads no body byte. Keyed by the caller (`principal.account_id`), not the tree owner: keyed by the
  owner, an editor at the limit would block the owner.
- Counted: every state-changing route of a signed-in person or device, except block and staged uploads (already capped
  per person by 03). Not counted: reads, share-link visitors, workers, data servers.
- Refusal: 503 `overloaded` with `Retry-After: 1`; the route's OpenAPI entry lists `overloaded`.
- One counter type: the realtime socket counter is generalised and used by both.
- Simplest alternative rejected: count inside `advisory_lock_account` — the connection is already taken by then, row
  locks (`FOR UPDATE`) are missed, it is keyed by the owner, and every component would need a new error mapping.

**Open: the default number (config key `max_writes_per_account`)**

| | 8 (second opinion) | 16 (session draft) |
|-|--------------------|--------------------|
| One person's share of the 50 connections | at most 16 % | at most 32 % |
| Accounts acting together to empty the pool | 7 | 4 |
| Legitimate refusals | person with >8 writes at once, e.g. 3 computers × 2 synced folders + web + phone all writing in the same second | practically none |
| Reversible | yes, config key | yes, config key |
| A refused legitimate write | desktop: comes back after its backoff (seconds, up to `retry_max`); web batch: 3 tries 1 s apart | same |

Decision: 16 (operator, 2026-12-18, "16 writes"). The second opinion differed on the number only.

**Follow-up named by the second opinion (not this loop):** sync-core maps `overloaded` to `Unexpected`; mapping it as
retryable with `Retry-After` would let the desktop retry after 1 s instead of its own backoff (`sync_api.md:146`,
open point 5).
