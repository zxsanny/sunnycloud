---
kind: queue-item
order: 720
source: _docs/02_task_plans/team-pool/design.md section 3 and section 4, steps 4 and 5
origin: operator
depends_on: [team-shared-pool, team-folders-on-sharing]
status: blocked
blocked_on: owner 2026-12-22 "wait, family members just see and use my data": family members do not lend storage; parked, not deleted
created: 2026-12-21
scanned: 2026-12-21
---
# Members lend disk space

## Problem
Only machines that hold the master key can keep copies, and they add no space.

## Outcome
A member's computer that stays on keeps encrypted copies it cannot read; first as second copies, then as added space in the pool.

## Code sections
`21_data_server` (a second role), `04_blobstore` (digest of the stored bytes, "held elsewhere"), `07a_quota` (size of the pool).

## Acceptance checks
The fault table of `design.md` section 3. A file leaves the main server only after two storage machines hold a proven copy (D66 A).

## Needs
Two machines beside the main server for the step that adds space.

## Constraints
No key, name or database row reaches a storage machine. The main server drops a file only after the proven copies exist.
