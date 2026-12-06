# Batch 170, loop 1: AZ-4530 Data servers tab on the admin page

**Batch**: 170
**Tasks**: AZ-4530_data_server_admin_page (one worker)
**Date**: 2026-12-06
**Tracker**: AZ-4530 → In Testing after the commit

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4530 | Done, live push not built | web: 5 test files for the tab (view state, list, add and the join code, revoke and rotate, key gate, tab visibility), 1105 web tests in all | review: 2 moved to the backlog |

## What was built

- A "Data servers" tab beside the other admin tabs (admins only; also a link in the shell navigation for admins):
  add a data server and see its join code once, list (name, state, last contact, confirmed key ids, "must enrol
  again"), rotate and revoke behind confirmations, the key gate with an override behind a warning that names the
  servers. Six calls added to the typed client from the generated schema; no new dependency.
- Details: `batch_170_AZ-4530_worker_notes.md`.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The realtime channel has no admin or data server frame | scope: live updates | not built, no stand-in; backlog `data-server-live-status-push.md` | unclear, for the owner |
| 2 | The page cannot learn which master key is waiting | AC-4 | the admin types the key id; backlog `data-server-gate-waiting-key-id.md` | unclear |
| 3 | The spec does not say in which states rotate and revoke apply | AC-3 | rotate for an enrolled server, revoke for any server not revoked | clear |

## CI parity

CI-parity: PASS, 2026-12-06 (web only; no Rust, migration or script change in this batch):
- `bun run lint`, `svelte-check` (0 errors), `bun run test` (86 files, 1105 tests), `vite build`: OK
- client drift: the generated client and OpenAPI snapshot are untouched and equal 11's document from batch 169

## Code Review Verdict

See `reviews/batch_170_loop1_review.md`.

## Next Batch

The buildable part of the copy slice is done. AZ-4518 to AZ-4521 wait for AZ-4517, which needs owner need N8.
