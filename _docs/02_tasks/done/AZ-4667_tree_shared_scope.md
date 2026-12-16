---
order: 842
origin: operator
depends_on: [AZ-4666]
---
# Sharing with users: reading and changing folders inside a share, limited to the shared item

**Task**: AZ-4667_tree_shared_scope
**Name**: Reading and changing folders inside a share, limited to the shared item
**Complexity**: 5 points
**Dependencies**: AZ-4666_sharing_user_shares
**Component**: 02 tree
**Tracker**: AZ-4667
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

The tree checks the account only. With a share, the account is the owner, so nothing limits a member to the shared item.

## Outcome

- `SharedTree` as in the contract; the rules run inside the transaction of each call.
- The calls for a person's own tree are unchanged.

Excluded: Commits (AZ-4668); HTTP.

## Acceptance Criteria

**AC-1: Reach**
Given a shared folder beside private files
When the member names a private node, a parent of the top, another account's node or a random id in any call
Then every answer is the same `NotFound` and nothing changes

**AC-2: Viewer**
Given a viewer's scope
When any change is called
Then `Forbidden`, also for a random id

**AC-3: The top**
Given an editor's scope
When the top is renamed, moved or deleted
Then `Forbidden`

**AC-4: Moves**
Given an editor
When an item is moved out of the share, or a private node in
Then refused, nothing moves

**AC-5: Vaults**
Given a vault below the shared folder
When the member lists, opens, deletes or moves around it
Then it is not listed or opened, and a folder that contains it cannot be deleted or moved

**AC-6: Ended share**
Given a scope opened before the end
When a change is called after it
Then refused, nothing changes

**AC-7: Gone top**
Given a deleted top, or a deleted folder above it
When any call
Then `NotFound`

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: a member's access to another account's files depends on this code (ADR-020) | Security audit | open | High |
