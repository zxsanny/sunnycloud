---
loop: 14
branch: dev
---
# Join code, token, removal, permission to lend

**Task**: AZ-4739_storage_machine_enrolment
**Name**: Join code, token, removal, permission to lend
**Description**: Storage machines of family members (step 4 of `team-pool/design.md`): join code, token, removal, permission to lend.
**Complexity**: 5 points
**Dependencies**: None
**Component**: 21 data_server, 01 identity, contracts
**Tracker**: AZ-4739
**Epic**: AZ-4473

## Problem
Family members cannot lend disk space: the only machine kind that keeps copies holds the master key.

## Acceptance Criteria
Scenarios S1, S2, S3, S11, S12 of `_docs/02_task_plans/storage-machines-of-members/feature-description.md`.

**AC-1**: A person allowed to lend adds a machine with a name and gets a one-time code valid for 15 minutes; the machine exchanges it for its own token. Only hashes are stored; two joins with one code enrol one machine.
**AC-2**: A person who signed up without an invite is refused until an admin allows it; an invited person and the first admin may lend at once. Turning the permission off blocks new machines only.
**AC-3**: A person sees and removes own machines only, another person's answers "not found"; an admin sees and removes all.
**AC-4**: A removed machine, and one whose owner is disabled or being deleted, is refused at its next request.
**AC-5**: A data server's code or token is never accepted here, nor a storage machine's there.
**AC-6**: After a restore of an older database earlier machines must join again.

Every criterion has a test of our own logic; real machines are checked once by hand and recorded.

## Scope
### Excluded
Token rotation: remove the machine and join again.

## Constraints
- `_docs/02_task_plans/storage-machines-of-members/decisions.md` D1 to D4 (owner, 2026-12-22); ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lending computer. Every time that decides something is the main server's.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: encrypted files of other people on a member's computer, public join route, a new token kind | security audit of this loop | open | High |
