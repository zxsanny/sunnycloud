---
loop: 14
branch: dev
---
# Web pages and deletion wording

**Task**: AZ-4745_storage_machine_pages
**Name**: Web pages and deletion wording
**Description**: Storage machines of family members (step 4 of `team-pool/design.md`): web pages and deletion wording.
**Complexity**: 5 points
**Dependencies**: AZ-4742
**Component**: 16 web_app, docs
**Tracker**: AZ-4745
**Epic**: AZ-4473

## Problem
Family members cannot lend disk space: the only machine kind that keeps copies holds the master key.

## Acceptance Criteria
Scenarios S1, S2, S9 of `_docs/02_task_plans/storage-machines-of-members/feature-description.md`.

**AC-1**: Account page, "Storage you lend": add a computer (code and the command to run), see its state and space, remove it.
**AC-2**: Admin: all lent computers with owner, space, copies and last contact; remove any; allow a person to lend; decide a mass-deletion stop.
**AC-3**: AC-27, the privacy page and the account deletion text say what happens to encrypted copies on lent computers.
**AC-4**: An ADR records the storage machine role.

Every criterion has a test of our own logic; real machines are checked once by hand and recorded.

## Scope
### Excluded
Phones and desktop apps.

## Constraints
- `_docs/02_task_plans/storage-machines-of-members/decisions.md` D1 to D4 (owner, 2026-12-22); ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lending computer. Every time that decides something is the main server's.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: encrypted files of other people on a member's computer, public join route, a new token kind | security audit of this loop | open | High |
