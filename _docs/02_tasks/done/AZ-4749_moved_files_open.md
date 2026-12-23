---
loop: 16
branch: dev
---
# Files on lent computers open straight away

**Task**: AZ-4749_moved_files_open
**Name**: Files on lent computers open straight away
**Description**: Files move out to lent computers (step 5 of `team-pool/design.md`).
**Complexity**: 5 points
**Dependencies**: AZ-4746, AZ-4748
**Component**: 04 blobstore, 21 data_server
**Tracker**: AZ-4749
**Epic**: AZ-4473

## Problem
Lent computers hold second copies only, so they add no space.

## Acceptance Criteria
Scenarios of `_docs/02_task_plans/files-move-to-lent-space/feature-description.md`.

**AC-1**: Whole reads and ranges of a moved file give the same bytes as before it left (M4).
**AC-2**: A holder that is off, silent, or sends a wrong chunk is replaced by the other within the same read; no byte of a wrong chunk is released, and a wrong copy stops counting (M5, M7).
**AC-3**: With no holder reachable the answer is `content_unavailable` with the reason `holders_offline`, and the file is not marked (M6).
**AC-4**: Eight random chunks of every copy of a moved file are read each week from its own computer; a wrong or absent one ends the proof.
**AC-5**: A data server is given a moved file through the server (M15).

Every criterion has a test of our own logic.

## Constraints
- `decisions.md` D1 to D3 of that folder; D66 (two copies of two people), D68. Ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lent computer. Every time that decides something is the main server's.
- Files up to 500 lines.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: a file may exist only on other people's computers | security audit of this loop | open | High |
