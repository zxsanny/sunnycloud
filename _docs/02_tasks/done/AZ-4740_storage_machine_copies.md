---
loop: 14
branch: dev
---
# Which copies a machine gets, and erase orders

**Task**: AZ-4740_storage_machine_copies
**Name**: Which copies a machine gets, and erase orders
**Description**: Storage machines of family members (step 4 of `team-pool/design.md`): which copies a machine gets, and erase orders.
**Complexity**: 5 points
**Dependencies**: AZ-4739
**Component**: 21 data_server
**Tracker**: AZ-4740
**Epic**: AZ-4473

## Problem
Family members cannot lend disk space: the only machine kind that keeps copies holds the master key.

## Acceptance Criteria
Scenarios S4, S9, S10, S11 of `_docs/02_task_plans/storage-machines-of-members/feature-description.md`.

**AC-1**: Each committed file is assigned to two machines of different owners when there are two, else to one; the copy is recorded before the first byte is handed out.
**AC-2**: A machine lists and fetches only its assigned files, in ranges of at most 64 MiB; a request without a range is refused.
**AC-3**: Files of an account being deleted are never handed out; its copies are ordered erased at the next contact, also during a stop, also when they were already waiting.
**AC-4**: The copy of a single deleted file is ordered erased 30 days after the server removed it. 200 user files gone within 24 hours stop this until an admin decides.
**AC-5**: A removed machine gets one answer only: erase everything.
**AC-6**: An erase order repeats until confirmed; a missing row or a refusal never erases anything.

Every criterion has a test of our own logic; real machines are checked once by hand and recorded.

## Scope
### Excluded
Moving files off the main server (AZ-4746).

## Constraints
- `_docs/02_task_plans/storage-machines-of-members/decisions.md` D1 to D4 (owner, 2026-12-22); ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lending computer. Every time that decides something is the main server's.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: encrypted files of other people on a member's computer, public join route, a new token kind | security audit of this loop | open | High |
