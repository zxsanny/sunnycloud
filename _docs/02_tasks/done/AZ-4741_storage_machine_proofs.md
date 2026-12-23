---
loop: 14
branch: dev
---
# Random questions prove a copy

**Task**: AZ-4741_storage_machine_proofs
**Name**: Random questions prove a copy
**Description**: Storage machines of family members (step 4 of `team-pool/design.md`): random questions prove a copy.
**Complexity**: 5 points
**Dependencies**: AZ-4740
**Component**: 21 data_server, 04 blobstore
**Tracker**: AZ-4741
**Epic**: AZ-4473

## Problem
Family members cannot lend disk space: the only machine kind that keeps copies holds the master key.

## Acceptance Criteria
Scenarios S5, S6, S7 of `_docs/02_task_plans/storage-machines-of-members/feature-description.md`.

**AC-1**: A copy counts only after the machine answered a fresh random question over its whole file and the server, checking every chunk of its own file in the same pass, got the same answer.
**AC-2**: Proven copies are asked again at a paced rate; a wrong answer stops the copy counting and it is fetched again.
**AC-3**: No answer is "unknown", never "damaged"; a question expires on the server's clock. A missing key on the server gives no verdict.
**AC-4**: A file being asked about is not handed out to that machine; a fetch cancels its proof.
**AC-5**: The machine reports free space and its limit; a report alone never makes a copy count.

Every criterion has a test of our own logic; real machines are checked once by hand and recorded.

## Scope
### Excluded
Questions about files the main server no longer holds (AZ-4746).

## Constraints
- `_docs/02_task_plans/storage-machines-of-members/decisions.md` D1 to D4 (owner, 2026-12-22); ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lending computer. Every time that decides something is the main server's.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: encrypted files of other people on a member's computer, public join route, a new token kind | security audit of this loop | open | High |
