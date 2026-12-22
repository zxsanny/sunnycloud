---
loop: 16
branch: dev
---
# The pages show the space over all disks

**Task**: AZ-4752_shared_space_on_the_pages
**Name**: The pages show the space over all disks
**Description**: Files move out to lent computers (step 5 of `team-pool/design.md`).
**Complexity**: 3 points
**Dependencies**: AZ-4747, AZ-4749, AZ-4751
**Component**: 12 web
**Tracker**: AZ-4752
**Epic**: AZ-4473

## Problem
Lent computers hold second copies only, so they add no space.

## Acceptance Criteria
Scenarios of `_docs/02_task_plans/files-move-to-lent-space/feature-description.md`.

**AC-1**: The admin's Lent computers page shows how much room lending adds and how much lies only on lent computers.
**AC-2**: A file whose holders are off says so in plain words in the viewer and on download.
**AC-3**: A removed computer that still gives files back is shown as leaving, with the number of files, to its owner and the administrator.
**AC-4**: The guide for lenders says what removing or switching off a computer means now.

Every criterion has a test of our own logic.

## Constraints
- `decisions.md` D1 to D3 of that folder; D66 (two copies of two people), D68. Ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lent computer. Every time that decides something is the main server's.
- Files up to 500 lines.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: a file may exist only on other people's computers | security audit of this loop | open | High |
