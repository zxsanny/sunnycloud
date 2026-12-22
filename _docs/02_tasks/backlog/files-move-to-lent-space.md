---
kind: queue-item
order: 730
source: _docs/02_task_plans/team-pool/design.md section 3 and section 4, step 5
origin: operator
depends_on: [storage-machines-of-members]
status: blocked
blocked_on: storage-machines-of-members (the code comes right after it; two connected computers are needed only for the check on real machines)
created: 2026-12-22
scanned: 2026-12-22
---
**Tracker**: AZ-4746

# Files move out to two lent computers and the pool grows

## Problem
Lent computers hold second copies only, so they add no space.

## Outcome
When the main disk needs room, a file leaves it after two storage machines of different members hold a proven copy, and the
shared pool counts the lent space.

## Code sections
`04_blobstore` (a file "held elsewhere" is not damaged: `reader/finding.rs`, `scrub/verify.rs`), `21_data_server`
(`copy/source.rs`), `07a_quota` (size of the pool), `03_transfer` downloads.

## Acceptance checks
The fault table of `design.md` section 3. Both machines are asked again right before the main server drops its file (D68);
a stored date never counts. Both off: "unavailable for now", never damaged (AC-73).

## Needs
Two machines beside the main server, of different members.

## Constraints
No key, name or database row reaches a storage machine. One guarded path drops a file. Always two copies (D66).
