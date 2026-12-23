---
kind: queue-item
order: 710
source: _docs/02_task_plans/team-pool/design.md section 4, step 2; D56 A
origin: operator
depends_on: [team-shared-pool]
status: done (AZ-4736, 2026-12-22)
blocked_on:
created: 2026-12-21
scanned: 2026-12-21
---
# Team folders built on in-place sharing

## Problem
A folder can be shared, but it always belongs to one person and disappears with the account. The 27 specs AZ-4474..4500 answer this
with a second access model (ADR-018, superseded).

## Outcome
An admin creates a team folder and adds people, also at the invite. It belongs to nobody and stays when a member leaves. A new
ADR amends ADR-020, a new smaller epic is decomposed, and AZ-4474..4500 are retired and closed in the tracker. The three items
that depend on them (`file-history-and-trash`, `departed-staff-access-removal`, `admin-panel-and-activity-log`) point to the new tasks.

## Code sections
`06_sharing`, `01_identity` (an account nobody signs in to), `02_tree` (the top folder may be shared), `05_sync_feed`, `11_http_api`,
web "Files" and Admin; desktop sync of a team folder as its own part. See `user-sharing/design.md` section 5.

## Acceptance checks
Members see and change the folder by role; a person outside gets 404 (AC-59, AC-84); removing a member ends access within 5 s
(AC-86); its bytes count in the shared pool.

## Needs
none

## Constraints
One access check: the one of `node_shares` in `02_tree`.
