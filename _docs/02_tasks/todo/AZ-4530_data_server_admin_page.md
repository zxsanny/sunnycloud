# The admin adds, lists, rotates and revokes data servers on the admin page

**Task**: AZ-4530_data_server_admin_page
**Name**: Data servers on the admin page
**Description**: A "Data servers" tab on the web admin page: add a data server and see its one-time join code, list data servers with their state and last contact, rotate or revoke one, and see or override the key rotation gate
**Complexity**: 3 points
**Dependencies**: AZ-4516_data_server_routes
**Component**: 16 web (admin pages)
**Tracker**: AZ-4530
**Epic**: AZ-4508 (E-33)

**Owns**: the admin side of decision D9 ("that should be done in an automated way, so no manual script running for the end users") and the admin override of D11's rotation gate. Found missing while settling AZ-4509: the routes (AZ-4516) serve this page and the pipeline (AZ-4521) wires them, but no task built the page.

## Problem

Enrolment is automatic (D9): the admin adds a data server on the admin page and hands its join code to the new server's setup. Without a page the admin has no way to start that, see which servers exist or take one away.

## Outcome

- An admin can add, list, rotate and revoke data servers from the browser, with no command line.
- The join code is shown once and never again.
- The admin sees which data servers hold which master key, and can override the gate with a clear warning.

## Scope

### Included
- A "Data servers" tab beside the existing admin tabs (`src/web/src/pages/admin/`), admins only.
- Add: a name field; on success the join code is shown once with its expiry, with a copy button and the text "give this to the new server's setup"; leaving the view hides it for good.
- List: name, state (waiting for join, active, revoked), last contact, key ids confirmed; empty state for zero data servers (AC-22: an install without data servers looks as today apart from this tab).
- Rotate and revoke, each behind a confirmation that says what happens (revoke: its access and its database copying stop within seconds).
- Key gate: when a new master key waits for data servers, which ones have not confirmed it, and an override behind a warning that those servers will count new files as "waiting for key".
- Live updates of state and last contact through the existing realtime channel, not by polling.

### Excluded
- The routes and business rules (AZ-4516, AZ-4511), copy status and alarms (AZ-4520 owns that view), takeover (AZ-4522 and later).

## Acceptance Criteria

**AC-1: Add shows the code once**
Given an admin on the Data servers tab
When they add a data server
Then the join code and its expiry are shown once; reloading or returning to the tab never shows it again

**AC-2: List**
Given zero, one or several data servers
When the tab opens
Then each is listed with state, last contact and confirmed key ids, and zero shows an empty state

**AC-3: Revoke and rotate**
Given an active data server
When the admin confirms revoke (or rotate)
Then the route is called once, the row changes state without a reload, and an error from the route is shown, never swallowed

**AC-4: Key gate**
Given a new master key not yet confirmed by every active data server
When the admin opens the tab
Then the missing servers are named, and the override is available only behind a warning naming them

**AC-5: Admins only**
Given a signed-in user who is not an admin
When they open the admin page
Then the Data servers tab is absent, as the other admin tabs are

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | join code view state | shown once, cleared on leave |
| AC-2 | list rendering from route data | rows and empty state |
| AC-3 | revoke and rotate actions | one call, state change, error shown |
| AC-4 | gate view | missing servers named, override behind warning |
| AC-5 | tab visibility | absent for non-admins |

## Constraints

- No join code, token or key in browser storage or logs.
- Plain words in the page: "data server", "join code", "revoke".

## Insertion points (existing code)

`src/web/src/pages/AdminPage.svelte`, `src/web/src/pages/admin/view.ts` (tabs), `src/web/src/pages/admin/InvitesTab.svelte` (a code shown once, the nearest pattern), `src/web/src/pages/admin/HealthTab.svelte`.

## Notes from batch 169 (AZ-4516, 2026-12-06)

- Routes (all under `/api/v1`, admin class): `POST /admin/data-servers` (add; the join code is only in this answer), `GET /admin/data-servers` (list; carries `needs_new_enrolment`), `POST /admin/data-servers/{id}/token-rotations` (204), `DELETE /admin/data-servers/{id}` (204), `GET /admin/master-keys/{key}/data-server-gate`, `PUT /admin/master-keys/{key}/data-server-gate-override`. The gate is read and overridden by master key id.
- `InvalidName` on add is 422 `invalid_name`. The typed client is already generated (`src/web/src/lib/api/generated/schema.d.ts`).
