---
loop: 14
branch: dev
---
# The program on the lending computer and its install

**Task**: AZ-4743_storage_machine_program
**Name**: The program on the lending computer and its install
**Description**: Storage machines of family members (step 4 of `team-pool/design.md`): the program on the lending computer and its install.
**Complexity**: 5 points
**Dependencies**: AZ-4742
**Component**: 21 data_server, 12 server, deploy
**Tracker**: AZ-4743
**Epic**: AZ-4473

## Problem
Family members cannot lend disk space: the only machine kind that keeps copies holds the master key.

## Acceptance Criteria
Scenarios S1, S4, S5, S6 of `_docs/02_task_plans/storage-machines-of-members/feature-description.md`.

**AC-1**: One command joins with the code, a folder and a limit; it then runs by itself and comes back after a restart.
**AC-2**: It copies assigned files, resumes a cut transfer, never takes more than its limit nor goes below the free space its owner keeps.
**AC-3**: It answers questions, erases what it is ordered to and confirms it; it never erases because of a refusal or an error.
**AC-4**: It re-reads its copies against its own checksums and reports damage.
**AC-5**: It needs no key and no database; logs carry ids only.

Every criterion has a test of our own logic; real machines are checked once by hand and recorded.

## Scope
### Excluded
Windows and macOS.

## Constraints
- `_docs/02_task_plans/storage-machines-of-members/decisions.md` D1 to D4 (owner, 2026-12-22); ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lending computer. Every time that decides something is the main server's.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: encrypted files of other people on a member's computer, public join route, a new token kind | security audit of this loop | open | High |
