# Code Review Report

**Batch**: AZ-4554 (live data server status on the admin page) | **Date**: 2026-12-19 | **Verdict**: PASS_WITH_WARNINGS

Named by ticket, not by number: loop 7 runs in its own worktree while the main session numbers its batches.

## Findings

| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| F1 | Low | Performance | `src/components/11_http_api/src/realtime/data_servers.rs` (`start`) | every `WatchDataServers 1` is one session check and one list read |
| F2 | Low | Maintainability | `src/components/11_http_api/src/realtime/data_servers.rs` (`look`) | a row that cannot be packed closes the socket |

### Finding Details

**F1: every `WatchDataServers 1` is one session check and one list read** (Low / Performance)
- Location: `data_servers::start`, called for each inbound `Watch 1`.
- Description: a client that sends the frame in a loop makes the server read the list once per frame. A non-admin is refused by 21 before any query (`check_admin` reads the actor snapshot); an admin's list is one indexed read of a table of a few rows. The channel has no inbound rate limit by owner decision 7 of `realtime.md` (2026-11-20), and `OpenShared` behaves the same way.
- Suggestion: none now; it goes with an inbound rate limit if one is ever added.
- Task: AZ-4554.

**F2: a row that cannot be packed closes the socket** (Low / Maintainability)
- Location: `look`, `encode_data_server_row(...).map_err(internal)`.
- Description: a time before 1970, a negative key id or a negative bundle version cannot go on the wire and ends the connection as an internal error. None of these can be stored (the times come from the server clock, the key ids and versions are positive by the schema), so it is a guard, not a path.
- Suggestion: keep it; the error is logged with the field name.
- Task: AZ-4554.

## Phases

1. **Context**: spec `_docs/02_tasks/in_progress/AZ-4554_data_server_live_status.md`, decisions DS-1 and DS-2 (`_docs/02_task_plans/data-server-live-status/decisions.md`), contracts `11_http_api/realtime.md` 0.5.0 and `01_identity/account_admin_and_guard.md` 1.5.0.
2. **Spec compliance**: AC-1 to AC-10 traced in the batch report; each has a test. Both contracts updated with the code (frames, look, the role change invariant, test rows, vectors).
3. **Quality**: no file over 500 lines (`frames.rs` 473, `session.rs` 427, `client.svelte.ts` about 460). No silent catch: a failed look is logged with `log_warn!` and skipped by design (AC-9).
4. **Security quick-scan**: only an admin gets rows (21's rule, `Actor::Admin(principal)`); a role change ends the sessions so a socket cannot keep an old admin role (DS-1, tagged `revisit-security`); the session is checked before each look (4401). A row carries no token, key or hash. No new input reaches SQL.
5. **Performance**: one list read per watching admin socket every 5 s; per-socket memory is the rows sent (a few). No N+1.
6. **Cross-task consistency**: follows `shared.rs` (one look, one send deadline, the same `End` path); the web client mirrors `follow` (replay after `Subscribe`).
7. **Architecture**: 11 calls 21 through the existing `DataServerServices` port; 01's change stays inside its repo and service; no new layer, no new port, no write hook.
