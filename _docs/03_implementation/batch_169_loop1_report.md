# Batch 169, loop 1: AZ-4516 data server routes

**Batch**: 169
**Tasks**: AZ-4516_data_server_routes (one worker; the parent regenerated the web client)
**Date**: 2026-12-06
**Tracker**: AZ-4516 → In Testing after the commit

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4516 | Done, status report route left to AZ-4520 | 11: the `dataserver` integration group (credential matrix, registry, ranges, join, rotated token, admin, unwired), the IDOR, CSRF, origin and parity matrices extended; 21: piece-wise repair offers (`repair::pieces`), accounts being deleted left out of the wanted list | review: 1 gap closed, 1 moved |

## What was built

- Auth class `DataServer` in 11's registry: the token is checked by 21 in a route layer before any handler or body
  read, one 403 for every refusal, the data server id only from the token; a rotated token goes out in the
  `Sunnycloud-Rotated-Token` response header (sensitive, never logged); the class is exempt from the version gate.
- Seven data server routes (enrolment exchange, key bundle fetch and confirm, wanted list, stored bytes by one closed
  range, repair needs, repair offer in pieces) and six admin routes (add, list, rotate, revoke, key gate read and
  override); `NotEligible` is 412. Routes table in `batch_169_AZ-4516_worker_notes.md`.
- 21: the repair offer is now piece-wise (`RepairIntake::offer_piece`), staged on the main server and resumed from the
  answered length, so a large file passes the proxy's body limit; receiving a piece holds no lock that holds back other
  data servers. Accounts in state `deleting` are no longer listed or handed out.
- `DataServerServices` and `HttpServer::with_data_servers`: without them every route of the family refuses everyone
  alike and calls nothing, so an installation with no data server is unchanged.
- Parent: the web OpenAPI snapshot and generated client regenerated (additive: 13 operations, 13 schemas, one security
  scheme; `svelte-check` 0 errors).

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | `src/server` builds `ApiServices` as a struct literal and was off limits | - | separate `DataServerServices`; AZ-4521 wires it | clear |
| 2 | No error code exists for "not eligible" | AC-4 | 412 `precondition_failed` | clear |
| 3 | The status report route's business port belongs to AZ-4520 | scope | left out; note in AZ-4520 | clear |
| 4 | AZ-4530 asks for live updates through the realtime channel, which carries no admin frame | AZ-4530 scope | page built to its acceptance criteria without live push; backlog note `data-server-live-status-push.md` | unclear, for the owner |

## CI parity

CI-parity: PASS, 2026-12-06:
- `rust-lint.sh`, quick checks (all five), `run-script-tests.sh`, `audit.sh`, `layering.py src`: OK
- no migration in this batch
- `check-coverage.sh`: both runs failed on one test, `sync-feed::hold_exhaustion` (a pool timeout after about 80 s at host
  load 40 to 96; recorded in the load-sensitive backlog since batch 161; it passes alone in under 4 s and depends on
  nothing this batch changed). The coverage gate applied to the data of the second run: overall 91.21 %, every critical
  path at or above its minimum.
- vault and test-clock legs of `sunnycloud-server`, `test_hold`: OK
- `check-it-suite.sh` (worker): 20 cases pass; web `svelte-check`: 0 errors

## Code Review Verdict

See `reviews/batch_169_loop1_review.md`.

## Next Batch

Batch 170 = AZ-4530 (the Data servers tab on the admin page). AZ-4518, AZ-4519, AZ-4520 and AZ-4521 stay blocked on owner need N8.
