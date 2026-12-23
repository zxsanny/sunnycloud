---
loop: 7
branch: loop/7-data-server-live-status
source: queue_item.md (batch 169 review of AZ-4530; tracker AZ-4554)
---
# The admin's Data servers tab shows state and last contact live

The admin page has a "Data servers" tab (AZ-4530): add a data server and see its join code once, list the data servers
with their state, last contact and confirmed master key ids, rotate or revoke one, and see or override the key gate.
AZ-4530's scope asked for "live updates of state and last contact through the existing realtime channel, not by
polling". That was not possible: the realtime channel (`GET /api/v1/realtime`, `realtime.md`) carries only the caller's
own account feed and one shared folder, so there was no frame an admin page could follow. The tab was built without
live push: it reads `GET /api/v1/admin/data-servers` when it opens and again after the admin's own action
(`src/web/src/pages/admin/DataServersTab.svelte:25`, the comment that names this task).

So today an admin who adds a data server and hands its join code to the new machine sees "Waiting for join" until they
leave the tab and come back. A data server that stops contacting the main server keeps its old "last contact" on the
screen. A data server that confirms a new master key is still named as missing by the key gate.

Who uses it: the install's admin (usually the owner), on the admin page, while setting up or watching data servers.
How often: rarely, a few minutes at a time; at most a handful of data servers per install.

What changes a row, all on the main server in the process that also serves the realtime socket:
21's enrolment (`src/components/21_data_server/src/enrolment/repo.rs`: add, join, rotation request, revoke, contact
that moves at most once per 30 s per data server, token mint and promote) and key delivery
(`src/components/21_data_server/src/delivery/key_repo.rs`: confirmed key ids, contact).

## Code sections / UI locations for this loop

From the queue item (agent-named in the review, copied as the loop's code sections):
`src/web/src/lib/realtime/frames.ts` and the web realtime client, `src/components/11_http_api/src/realtime/`, the
contract `_docs/02_document/contracts/11_http_api/realtime.md`, the places in 21's enrolment where the state changes,
and the Data servers tab (`src/web/src/pages/admin/DataServersTab.svelte`, `dataServers.ts`, `DataServerGate.svelte`).

## Outcome

While the Data servers tab is open, each row shows the data server's current state, last contact and confirmed key ids
within seconds of the change, pushed over the realtime channel as data. No timer, and no "changed, read again" frame.
Only admins receive these rows.

## Scope

In: an admin-only frame kind for data server rows (additive to the wire contract), published where 21 changes a row,
delivered to admin sockets only, and applied by the Data servers tab and its key gate view.

Out: copy status and alarms on the Health tab (AZ-4520 built them as a report; they are not part of this tab, and a
later frame can carry them: the frame table is additive); takeover (AZ-4522); native clients (no native client uses
the realtime channel).

## Acceptance checks (from the queue item)

- An admin-only frame kind (data server id, state, last contact, confirmed key ids) in `realtime.md`, the Rust
  encoder and the web decoder, following the contract's frame version rules.
- Published from where the state changes (join, rotate, revoke, contact moving at most every 30 s), to admin
  subscribers only, authorised as the admin routes are.
- The Data servers tab applies the frames instead of re-reading the list.

Numbers and the exact behaviour: `decisions.md` beside this file and the task spec.

## Flagged concerns

| concern | policy / owner | status | severity |
|---------|----------------|--------|----------|
| Data server names, ids and key ids go over a channel every signed-in user holds: a socket of a non-admin, or of an admin who lost the role, must get none | DS-1 in `decisions.md`: a role change ends the account's browser sessions; admin check at watch, session check before each push (operator 2026-12-19); `revisit-security` | resolved | high |
| A new frame kind is a wire format; a released frame never changes its field list | DS-2 in `decisions.md`: per-socket look every 5 s, full-row frames, diff per socket (operator 2026-12-19) | resolved | medium |
