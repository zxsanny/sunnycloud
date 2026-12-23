---
loop: 16
branch: dev
---
# Files leave the main disk when it runs full

**Task**: AZ-4750_files_leave_a_full_disk
**Name**: Files leave the main disk when it runs full
**Description**: Files move out to lent computers (step 5 of `team-pool/design.md`).
**Complexity**: 5 points
**Dependencies**: AZ-4747, AZ-4749
**Component**: 21 data_server
**Tracker**: AZ-4750
**Epic**: AZ-4473

## Problem
Lent computers hold second copies only, so they add no space.

## Acceptance Criteria
Scenarios of `_docs/02_task_plans/files-move-to-lent-space/feature-description.md`.

**AC-1**: Below 15 % free files are chosen, largest first, older than 30 days, no previews, each with proven copies of two people; choosing stops when what is under way reaches 20 % free (M1, M2).
**AC-2**: A file leaves only when both computers answered a question asked for this very move and every condition of a good copy holds in the same transaction; an answer to an earlier question never counts.
**AC-3**: The file is deleted only after the mark is committed; a failure in between keeps the file.
**AC-4**: A move not finished within 24 hours is dropped and may start again.

Every criterion has a test of our own logic.

## Constraints
- `decisions.md` D1 to D3 of that folder; D66 (two copies of two people), D68. Ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lent computer. Every time that decides something is the main server's.
- Files up to 500 lines.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: a file may exist only on other people's computers | security audit of this loop | open | High |
