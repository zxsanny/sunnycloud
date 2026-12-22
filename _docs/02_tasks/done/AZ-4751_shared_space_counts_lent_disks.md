---
loop: 16
branch: dev
---
# The shared space counts lent disks

**Task**: AZ-4751_shared_space_counts_lent_disks
**Name**: The shared space counts lent disks
**Description**: Files move out to lent computers (step 5 of `team-pool/design.md`).
**Complexity**: 3 points
**Dependencies**: AZ-4746
**Component**: 21 data_server, 07a quota
**Tracker**: AZ-4751
**Epic**: AZ-4473

## Problem
Lent computers hold second copies only, so they add no space.

## Acceptance Criteria
Scenarios of `_docs/02_task_plans/files-move-to-lent-space/feature-description.md`.

**AC-1**: The free shared space is that of the main server plus `min(sum/2, sum - largest)` over the people who lend, less the bytes that moved out, never below what the main server has.
**AC-2**: A computer counts when it was heard from in at least 90 % of the hours of the last 7 days (of its life when younger, at least 24 hours).
**AC-3**: Uploads are still admitted by the real room of the main disk.

Every criterion has a test of our own logic.

## Constraints
- `decisions.md` D1 to D3 of that folder; D66 (two copies of two people), D68. Ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lent computer. Every time that decides something is the main server's.
- Files up to 500 lines.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: a file may exist only on other people's computers | security audit of this loop | open | High |
