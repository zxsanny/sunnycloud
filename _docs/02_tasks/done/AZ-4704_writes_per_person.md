---
loop: 4
branch: loop/4-waiting-requests-per-person
---
# One person cannot use up all database connections

**Task**: AZ-4704_writes_per_person
**Name**: Writes under way per person
**Description**: A person has at most a fixed number of writes under way; one more is refused as overloaded and retried.
**Complexity**: 3 points
**Dependencies**: None
**Component**: 11 http_api (with shared config, 12 server wiring)
**Tracker**: AZ-4704
**Epic**: AZ-3644 (E-21)

## Problem

Writes into one account's tree wait for each other under the account's lock, and a waiting request holds one of the
server's 50 database connections for up to 30 s. Nothing limits how many such requests one person has under way, so
one person (by a client bug or on purpose) who sends about 50 slow writes at once makes the server slow or failing for
everybody else. An editor of a shared folder can do it in the owner's tree as well.

## Outcome

- A person has at most `max_writes_per_account` writes under way (default 16, operator 2026-12-18).
- One more is refused with the overload answer the API already uses (503 `overloaded`, `Retry-After: 1`), before the
  server reads its body or takes a database connection; the client tries again.
- Nobody else notices: another person's write goes through at once.

## Scope

### Included
- Counting, per signed-in caller (session or device token; an admin counts as a person), every state-changing request
  on the public listener, except block and staged uploads.
- The config key `max_writes_per_account` (1 to 1000, default 16).
- `overloaded` in the documented answers of every counted route (OpenAPI document, generated web typings).
- Contract text: the API surface and the client protocol name the cap and the answer.

### Excluded
- Reads; block and staged uploads (already limited per person by the transfer component's in-flight cap).
- Share-link visitors, workers and data servers: no person behind them; their own limits apply.
- A bound over several people together: each person is bounded, the pool is not partitioned.
- Desktop sync retrying after the server's `Retry-After` instead of its own backoff (sync-core maps `overloaded` to an
  unexpected error today, `sync_api.md` open point 5): follow-up, queue item at loop close.

## Acceptance Criteria

**AC-1: The next write beyond the cap is refused, untouched**
Given a person with 16 writes under way
When the same person sends a 17th write
Then it is answered 503 `overloaded` with `Retry-After: 1` within 100 ms, no body byte is read and no handler runs

**AC-2: Another person is not affected**
Given person A with 16 writes under way
When person B sends a write
Then B's write is handled normally (not refused by this cap)

**AC-3: A refused write succeeds when repeated later**
Given person A was refused at the cap
When one of A's writes ends (answered, failed, cancelled by the client, or ended by a panic) and A repeats the refused write
Then the repeated write is handled normally

**AC-4: Only the person's writes count**
Given a person with 16 writes under way
When the same person sends a read, a block upload or a staged upload
Then it is not refused by this cap; and a share-link visitor, a worker or a data server is never counted

**AC-5: The documents name the answer**
Given the generated OpenAPI document
When a route is counted by the cap
Then its responses list `overloaded` (503); a route that is not counted does not gain it

**AC-6: Normal clients are not refused**
Given one person with 3 computers syncing 2 folders each, a web tab uploading and a phone backing up
When they all write at the same time
Then at most 9 writes are under way (desktop: one per folder pair; web: a staged batch commit and one large commit;
phone: one), below the cap of 16

## Non-Functional Requirements

**Performance**
- The check adds no database call and no I/O; one short in-memory lock per counted request.

**Reliability**
- A counted write always gives its place back when it ends, whatever the outcome (answer, error, client gone, panic).
- After a restart every count starts at zero.

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | the per-account counter at its limit | the next admit for the same account is refused |
| AC-2 | counter at the limit for A | an admit for B succeeds |
| AC-3 | a permit dropped | the same account is admitted again; no entry left for an account with nothing under way |
| AC-4 | which route specs are counted | state-changing user routes yes; GET/HEAD, Block, Staged, Public, ShareGrant, Worker, DataServer no |
| AC-5 | OpenAPI responses of a counted and an uncounted route | `overloaded` only on the counted one |
| AC-1 | config key | out-of-range values refused at start; default 16 |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-2, AC-3 | router with a cap of 2 and a held write route, two accounts | A holds 2 writes; A sends a 3rd; B sends one; A's first ends; A repeats | A's 3rd is 503 `overloaded` + `Retry-After: 1` and its handler never ran; B's passes; the repeat passes | Reliability |
| AC-4 | same router, A at the cap | A sends a GET | handled normally | — |
| AC-6 | client code (desktop pair worker, web transfer limits) | count of writes sent at once | documented in the batch report with file:line | — |

## Constraints

- No new service or table; the count lives in the server process (`architecture.md`: one server process).
- The refusal happens after the caller is known and before the body is read or a database connection taken.
- The existing per-account socket counter is reused rather than adding another counter type.

## Risks & Mitigation

**Risk 1: a place is never given back**
- *Risk*: a write that ends without giving back its place leaves the person refused until restart.
- *Mitigation*: the place is a value dropped with the request, as the existing caps do; unit test on drop.

**Risk 2: a lock-taking write is not counted**
- *Risk*: a route that takes the account lock but is not marked state-changing escapes the cap.
- *Mitigation*: the counted set comes from the same `state_changing` flag the route registry validates; a unit test
  lists the counted routes.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The number 16 vs 8 (second opinion) | WR-1, operator 2026-12-18: 16 | resolved | Medium |
| Phone apps' reaction to 503 on a write not verified | follow-up check at smoke | open | Low |

## Contract

Updates `_docs/02_document/contracts/11_http_api/api_v1_surface.md` (cap and answer),
`_docs/02_document/contracts/03_transfer/client_protocol.md` (`overloaded` beyond block and staged routes) and
`_docs/02_document/common-helpers/01_helper_config.md` (new key; the key table lives there, not in `sc_config.md`).
