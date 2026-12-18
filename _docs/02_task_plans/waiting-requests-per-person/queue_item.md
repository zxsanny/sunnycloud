---
kind: queue-item
order: 510
source: cumulative review of batches 237-239 and the second opinion on decision D5
origin: review
severity: medium
depends_on: []
status: claimed
loop: 4
branch: loop/4-waiting-requests-per-person
created: 2026-12-17
---
# One person must not be able to use up all database connections

## Problem
The writes of one account run one after the other under the account's lock. A request that waits for its turn holds a
database connection for up to 30 s (`db_statement_timeout`). The server has 50 connections (`db_pool_max`,
`src/shared/config/src/table.rs`) and no limit on the requests of one person, so somebody who sends 50 slow writes at once
can make the server answer everybody else slowly or with an error. This is older than sharing; an editor can do it in the
owner's tree as well. Read in the code, not tried against a running server.

## Outcome
A person has at most a fixed number of writes under way. One more is refused with the answer the API already uses for
overload, and the client tries again.

## Code sections
`src/components/03_transfer/src/caps.rs` (blocks in flight per person, the pattern to follow),
`src/components/11_http_api/src/` (gate, extractors), `src/shared/config/src/table.rs`.

## Acceptance checks
With one person at the limit, a write of another person goes through at once; the refused write succeeds when repeated later.

## Needs
none

## Constraints
No new service or table. The sync clients must not be refused in normal use: check how many writes they send at once first.
