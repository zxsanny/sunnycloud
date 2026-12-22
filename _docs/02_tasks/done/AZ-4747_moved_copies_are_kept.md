---
loop: 16
branch: dev
---
# Copies of moved files are never lost

**Task**: AZ-4747_moved_copies_are_kept
**Name**: Copies of moved files are never lost
**Description**: Files move out to lent computers (step 5 of `team-pool/design.md`).
**Complexity**: 5 points
**Dependencies**: AZ-4746
**Component**: 21 data_server
**Tracker**: AZ-4747
**Epic**: AZ-4473

## Problem
Lent computers hold second copies only, so they add no space.

## Acceptance Criteria
Scenarios of `_docs/02_task_plans/files-move-to-lent-space/feature-description.md`.

**AC-1**: A copy of a moved file is never listed for fetching, for a question or as a new copy, and never ordered erased while the file is away, unless its account or the file itself is deleted.
**AC-2**: With fewer than two people holding a good copy, every computer that still holds the file is asked to offer it, and the installed file is an ordinary file again (M8).
**AC-3**: A removed computer, also one whose owner is gone, gets the order to erase everything only when no moved file needs it; until then it gives those files back and gets nothing new (M9, M11).
**AC-4**: A lowered limit never erases a copy of a moved file before that file is back (M10).
**AC-5**: A file missing after an older database was restored is asked for from every computer that says it holds it (M14).

Every criterion has a test of our own logic.

## Constraints
- `decisions.md` D1 to D3 of that folder; D66 (two copies of two people), D68. Ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lent computer. Every time that decides something is the main server's.
- Files up to 500 lines.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: a file may exist only on other people's computers | security audit of this loop | open | High |
