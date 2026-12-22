---
loop: 16
branch: dev
---
# The server knows a file that moved out from one that is lost

**Task**: AZ-4746_files_that_moved_out
**Name**: The server knows a file that moved out from one that is lost
**Description**: Files move out to lent computers (step 5 of `team-pool/design.md`).
**Complexity**: 5 points
**Dependencies**: AZ-4744
**Component**: 04 blobstore
**Tracker**: AZ-4746
**Epic**: AZ-4473

## Problem
Lent computers hold second copies only, so they add no space.

## Acceptance Criteria
Scenarios of `_docs/02_task_plans/files-move-to-lent-space/feature-description.md`.

**AC-1**: A committed file marked moved out is never marked damaged or missing by the reader, the scrub or the missing-file check, and never reported by `doctor`.
**AC-2**: It can be deleted, restored from the trash and collected like any other file (M12).
**AC-3**: Only a file that carries the mark can be removed by the new port; a file present although marked loses the mark and stays (M13).
**AC-4**: An installed offer clears the mark.

Every criterion has a test of our own logic.

## Constraints
- `decisions.md` D1 to D3 of that folder; D66 (two copies of two people), D68. Ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lent computer. Every time that decides something is the main server's.
- Files up to 500 lines.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: a file may exist only on other people's computers | security audit of this loop | open | High |
