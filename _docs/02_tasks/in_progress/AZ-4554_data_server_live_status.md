---
loop: 7
branch: loop/7-data-server-live-status
---
# The Data servers tab shows each data server's state and last contact live

**Task**: AZ-4554_data_server_live_status
**Name**: Live data server rows on the admin page
**Description**: While an admin has the Data servers tab open, the realtime socket pushes each data server row that changed, as data; a role change ends the account's browser sessions so the socket's admin check stays true
**Complexity**: 5 points
**Dependencies**: AZ-4530_data_server_admin_page, AZ-4520_copy_status_and_alarms (both done)
**Component**: 11 http_api (realtime), 16 web (admin page, realtime client), 01 identity (role change); contract `realtime.md`, `account_admin_and_guard.md`
**Tracker**: AZ-4554
**Epic**: AZ-4508 (E-33)

**Owns**: the live-update line of AZ-4530's scope ("Live updates of state and last contact through the existing realtime
channel, not by polling"). Decisions DS-1 and DS-2 (`_docs/02_task_plans/data-server-live-status/decisions.md`,
operator 2026-12-19).

## Problem

The Data servers tab reads its list when it opens and after the admin's own action
(`src/web/src/pages/admin/DataServersTab.svelte:25`). A data server that joins, stops contacting the main server or
confirms a new master key is not shown until the admin leaves the tab and returns. The realtime channel carries only the
caller's own account feed and one shared folder, so the tab had nothing to follow.

## Outcome

- While the tab is open, each row shows the data server's current state, last contact, confirmed key ids and "must
  enrol again" within 6 seconds of the change, with no reload and no timer in the browser.
- Only admins receive data server rows, and an account that stops being an admin stops receiving them as fast as the
  admin routes refuse it.

## Scope

### Included
- **Frames** (contract `realtime.md`, a new admin block of numbers, additive; `Hello.version` stays 1):
  - `WatchDataServers` 0x60, client to server, `watch` u8: 1 start (or look at once when already watching), 0 stop.
  - `DataServerRow` 0x70, server to client: one full row as the REST item of `GET /admin/data-servers`: `id`, `state`
    u8 (1 waiting for join, 2 enrolled, 3 revoked), `added_at` u64 µs since the Unix epoch, `name` utf8,
    `confirmed_key_ids` (list of u16), flags: `enrolled_at`, `revoked_at`, `last_contact_at` (u64 µs), `bundle_version`
    (u64), `needs_new_enrolment` (bool).
- **Server** (`src/components/11_http_api/src/realtime/data_servers.rs`, a new file like `shared.rs`): on `Watch` the
  socket checks `Scope::Admin` on its principal; a non-admin's `Watch` is ignored and logged (no rows, no close). While
  watching, it looks at once and then every `data_server_look` (a `RealtimeLimits` field, 5 s): the session check
  (`PrincipalRevalidator::revalidate`, close 4401 when it fails), then the same `DataServerEnrolment::list` the REST
  route calls, then one `DataServerRow` for each row that differs from what this socket sent last (all rows after a
  start). A failed list read is logged and that look is skipped; the socket stays open. `Watch 0` forgets the rows sent.
- **Identity**: `AccountAdmin::set_role` ends the account's sessions (not its device tokens) in the same transaction
  when the role really changes; an unchanged role ends nothing. Contract `account_admin_and_guard.md` says so.
- **Web**: the realtime client gets `watchDataServers(on)`, sent again after every (re)subscribe as `follow` is, and a
  handler for `DataServerRow`. The tab starts the watch when it opens and stops it when it closes; a pushed row
  replaces the row with its id or is added. The REST list stays for the first paint and for when the socket is not live;
  once a row was pushed, a REST answer does not overwrite it. After the admin's own action the tab sends `Watch 1`
  again (the server looks at once) when the socket is live, and reads the list over REST when it is not.
- **Key gate panel**: re-reads the gate only when a row's state or confirmed key ids change, never on a last contact move.

### Excluded
- Copy status and alarms on the Health tab (AZ-4520): a later frame of the same block can carry them.
- Native clients (none uses the realtime channel), takeover (AZ-4522).

## Acceptance Criteria

**AC-1: A change shows without a reload**
Given an admin with the Data servers tab open and the socket live
When a data server joins, is revoked, has its last contact move, confirms a new master key, or needs to enrol again
after a database epoch change
Then its row shows the new value within 6 s, and the browser sent no request for it

**AC-2: Only changed rows are sent**
Given a watching socket and 3 data servers of which 1 changes
When the next look runs
Then exactly 1 `DataServerRow` is sent; with no change, 0

**AC-3: A pushed row equals the REST item**
Given any data server
When it is pushed
Then every field of the frame equals the same item of `GET /api/v1/admin/data-servers` read at the same moment

**AC-4: Admins only**
Given a socket of a signed-in user who is not an admin
When it sends `WatchDataServers 1`
Then it receives 0 `DataServerRow` frames and its connection stays open

**AC-5: A role change ends the account's browser sessions**
Given an admin with the tab open
When another admin (or the CLI) makes them a user
Then their socket closes 4401 within 5 s and no `DataServerRow` reaches it after the role commit plus 3 s; their
device tokens keep working; an update that sends the same role ends no session

**AC-6: Reconnect**
Given the tab open and the socket dropped and reconnected
When the client subscribes again
Then it sends `WatchDataServers 1` again and receives every row within 6 s

**AC-7: The admin's own action**
Given the tab open and the socket live
When the admin revokes (or rotates, or adds) a data server
Then the row shows the new state within 2 s

**AC-8: Nothing for an install without data servers**
Given zero data servers
When the tab is open for 60 s
Then 0 `DataServerRow` frames are sent and the tab shows its empty state as today

**AC-9: A failed look does not cut the socket**
Given a watching socket
When one list read fails
Then the socket stays open, the account feed keeps working, and the next look sends what changed

**AC-10: The gate panel follows the rows**
Given the key gate panel showing a key that server X has not confirmed
When X confirms that key
Then the panel stops naming X within 6 s; a last contact move alone causes 0 gate reads

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-2, AC-3 | the row diff against the last sent rows | only changed rows; full set after start; forgotten after stop |
| AC-3 | `DataServerRow` pack and unpack, Rust and TypeScript, shared vectors (V-01, V-02 lines) | identical bytes both ways; hostile lines refused |
| AC-4 | `Watch` from a non-admin principal | no rows, socket open |
| AC-5 | `set_role` with a changed and an unchanged role | sessions revoked only on change; device tokens kept |
| AC-6 | web client replays the watch after resubscribe | `WatchDataServers 1` sent again |
| AC-7, AC-1 | tab applies a pushed row; REST answer does not overwrite it; own action re-sends watch | rows as pushed |
| AC-9 | list read fails once | logged, socket open, next look sends |
| AC-10 | gate re-read signature | read on state or key change, not on contact |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-4, AC-5 | real `serve` on PostgreSQL, an admin and a user socket, one data server added | watch, then revoke and demote | rows within 6 s to the admin only; 4401 after the demote | RT-06 twin |

## Constraints

- No polling between the browser and the server: the browser sends no timed request; the server's look reads its own
  database, as the shared-folder look and the feed's safety recheck do (`realtime.md`).
- Client-to-server frames stay fixed-width integers (`realtime.md:24`).
- Rows never carry a token, a join code, a hash or a key (`DataServerView` has none).
- New realtime code goes in its own file: `session.rs` (412 lines) and `frames.rs` (466 lines) are near the 500-line cap.

## Insertion points (existing code)

`src/components/11_http_api/src/realtime/` (`session.rs` loop and `inbound`, `frames.rs` `decode_client`, `mod.rs`
`RealtimeLimits`, new `data_servers.rs`), `src/components/11_http_api/tests/fixtures/realtime_frames.txt`;
`src/components/01_identity/src/accounts.rs` `set_role` (`revoke_all` at `:51`), the `set_role` test doubles in
`src/components/07_admin/tests/support/` and `src/components/01_identity/tests/account_finalize.rs`;
`src/web/src/lib/realtime/` (`frames.ts`, `schemes.ts`, `client.svelte.ts`), `src/web/src/app/realtime.ts`,
`src/web/src/pages/admin/DataServersTab.svelte`, `dataServers.ts`, `DataServerGate.svelte`; contracts
`_docs/02_document/contracts/11_http_api/realtime.md`, `_docs/02_document/contracts/01_identity/account_admin_and_guard.md`.

## Risks & Mitigation

**Risk 1: rows leak to a non-admin**
- *Mitigation*: the admin check at `Watch` (AC-4) and the session check before every look (AC-5), both tested.

**Risk 2: a promoted or demoted person is surprised by a sign-in**
- *Mitigation*: accepted with DS-1; the CLI promote and demote print that the person's browser sessions ended.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: data server rows over a channel every signed-in user holds; a role change now ends the account's browser sessions (DS-1) | Operator, 2026-12-19 | accepted (DS-1) | High |
| A new frame block is frozen once released (DS-2) | Operator, 2026-12-19 | accepted (DS-2) | Medium |
