---
loop: 4
branch: loop/4-waiting-requests-per-person
source: queue_item.md (cumulative review of batches 237-239)
---
# One person must not be able to use up all database connections

Writes into one account's tree run one after the other under the account's advisory lock
(`pg_advisory_xact_lock`, `src/shared/db/src/tx.rs:95`). It is taken inside a transaction by tree writes, commits,
restores, sharing member changes, vault creation and upload aborts. A request that waits for the lock holds a pooled
database connection for up to `db_statement_timeout` (30 s); the pool has `db_pool_max` = 50 connections
(`src/shared/config/src/table.rs:107`). Nothing limits how many of these requests one person has under way, so one
person who sends about 50 slow writes at once makes the server slow or failing for everybody. An editor of a shared
folder writes under the owner's lock, so this works in someone else's tree as well. Read in the code, not tried
against a running server. Older than sharing.

Who is affected: every other person on the same server (the operator's household or team). Who could do it: any
signed-in person or device, by a bug in a client or on purpose.

What exists already: per-person caps for block and staged uploads (`src/components/03_transfer/src/caps.rs`,
answered 503 `overloaded` + `Retry-After`, `client_protocol.md:42`) and for open WebSockets
(`src/components/11_http_api/src/realtime/cap.rs`). No general cap on other writes.

## Code sections / UI locations for this loop

From the queue item (agent-named in the review, copied as the loop's code sections):
`src/components/03_transfer/src/caps.rs` (blocks in flight per person, the pattern to follow),
`src/components/11_http_api/src/` (gate, extractors), `src/shared/config/src/table.rs`.

## Outcome

A person has at most a fixed number of writes under way. One more is refused with the answer the API already uses
for overload (503 `overloaded` with `Retry-After`), and the client tries again.

## Scope

In: state-changing requests of a signed-in person or device on the public listener. Out: reads; block and staged
uploads (already capped per person by 03); share-link visitors, workers and data servers (no person behind them; their
own limits apply); the total over several people (each person is bounded, the pool is not partitioned).

## Acceptance checks (from the queue item)

- With one person at the limit, a write of another person goes through at once.
- The refused write succeeds when repeated later.
- The sync clients are not refused in normal use.

Numbers and the exact counted set: `decisions.md` beside this file and the task spec.

## Flagged concerns

| concern | policy / owner | status | severity |
|---------|----------------|--------|----------|
| The cap is a number: too low refuses legitimate clients, too high leaves the pool open to one person | WR-1 in `decisions.md`: 16, operator 2026-12-18 | resolved | medium |
