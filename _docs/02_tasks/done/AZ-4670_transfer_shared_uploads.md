---
order: 845
origin: operator
depends_on: [AZ-4668]
---
# Sharing with users: uploads belong to the person who sends them

**Task**: AZ-4670_transfer_shared_uploads
**Name**: Uploads belong to the person who sends them
**Complexity**: 5 points
**Dependencies**: AZ-4668_tree_shared_commits
**Component**: 03 transfer
**Tracker**: AZ-4670
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

Upload sessions, commit ids and limits are keyed by the account that owns the tree.

## Outcome

- Sessions, staged files and receipts are keyed by owner and person; limits count per person.
- The owner's quota is reserved. Uploads under way during the upgrade resume.

Excluded: HTTP routes.

## Acceptance Criteria

**AC-1: Own session**
Given two editors with the same key
When both start
Then each gets a session, and only its starter can continue or commit it

**AC-2: Commit ids**
Given two editors with the same commit id
When both commit a batch
Then each gets its own result

**AC-3: Limits**
Given an editor at the limit of parallel blocks
When the owner uploads
Then the owner is not refused

**AC-4: Moved file**
Given a file moved out of the share during an upload
When the editor commits with its old revision
Then a new file appears in the share and the moved one is unchanged

**AC-5: Ended share**
Given an upload under way
When the share ends
Then the next start, block and commit are refused

**AC-6: Quota**
Given an owner near the limit
When editors start uploads at once
Then usage and reservations never exceed the owner's quota

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
