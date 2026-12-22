---
loop: 14
branch: dev
---
# A damaged file is repaired from a lent copy

**Task**: AZ-4744_storage_machine_repair
**Name**: A damaged file is repaired from a lent copy
**Description**: Storage machines of family members (step 4 of `team-pool/design.md`): a damaged file is repaired from a lent copy.
**Complexity**: 3 points
**Dependencies**: AZ-4742, AZ-4743
**Component**: 21 data_server
**Tracker**: AZ-4744
**Epic**: AZ-4473

## Problem
Family members cannot lend disk space: the only machine kind that keeps copies holds the master key.

## Acceptance Criteria
Scenarios S8 of `_docs/02_task_plans/storage-machines-of-members/feature-description.md`.

**AC-1**: A file marked damaged or missing is asked for from a machine that holds a proven copy, and installed only after the main server's own check.
**AC-2**: The offered length is compared with the record on the first piece; a wrong length is refused before anything is stored.
**AC-3**: One machine's bad offers do not hold back repairs from others.

Every criterion has a test of our own logic; real machines are checked once by hand and recorded.

## Scope
### Excluded
Reading a file directly from a machine (AZ-4746).

## Constraints
- `_docs/02_task_plans/storage-machines-of-members/decisions.md` D1 to D4 (owner, 2026-12-22); ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lending computer. Every time that decides something is the main server's.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: encrypted files of other people on a member's computer, public join route, a new token kind | security audit of this loop | open | High |
