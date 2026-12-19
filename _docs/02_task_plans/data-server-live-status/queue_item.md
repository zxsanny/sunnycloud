---
kind: queue-item
order: 500
source: batch 169 review (AZ-4530); tracker AZ-4554
origin: agent
severity: medium
depends_on: [AZ-4520]
status: claimed
loop: 7
branch: loop/7-data-server-live-status
blocked_on:
created: 2026-12-06
scanned: 2026-12-07
---
# Live data server state on the admin page needs a realtime frame (not planned yet)

**Found**: 2026-12-06, batch 169 review, while preparing AZ-4530 (the admin page for data servers).
**Component**: 11 http_api (realtime), 16 web, contract `realtime.md`. **Tracker**: AZ-4554 (split from AZ-4530 in the cumulative review of batches 167-170; build it together with AZ-4520's status view).

AZ-4530's scope asks that the Data servers tab shows state and last contact "through the existing realtime channel,
not by polling". The channel carries only the account sync feed today (changes, thumbnail states, reset;
`src/web/src/lib/realtime/frames.ts`, `src/components/11_http_api/src/realtime/`), so there is no frame an admin page
can subscribe to for data server state, and the project forbids a timer or a "changed, read again" signal as a
stand-in (`coderule.md`, no polling between a server and its web clients).

AZ-4530 is therefore built to its acceptance criteria without live push: the list loads when the tab opens and a row
changes from the admin's own action. To add live push, one task has to:

- add an admin-only frame kind (data server id, state, last contact, confirmed key ids; additive to the wire contract,
  AC-64) to `realtime.md`, the Rust encoder and the packbin decoder, with the frame version rules the contract names;
- publish it from where the state changes (21's enrolment: join, rotate, revoke, contact moves at most every 30 s) to
  the admin subscribers only, authorised as the admin routes are;
- make the Data servers tab apply the frames in place of re-reading the list.

Alarms and copy status (AZ-4520) will want the same channel, so the frame should be general ("data server status"),
not state-only. Decide with AZ-4520's status view before building.
