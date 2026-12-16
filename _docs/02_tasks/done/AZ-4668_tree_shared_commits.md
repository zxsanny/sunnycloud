---
order: 843
origin: operator
depends_on: [AZ-4667]
---
# Sharing with users: saving files inside a share, with their author

**Task**: AZ-4668_tree_shared_commits
**Name**: Saving files inside a share, with their author
**Complexity**: 3 points
**Dependencies**: AZ-4667_tree_shared_scope
**Component**: 02 tree
**Tracker**: AZ-4668
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

A save follows the revision it is based on to that revision's file, wherever it lies.

## Outcome

- `SharedTree::publish` follows the contract's rules.
- `revisions.created_by` names the member.

Excluded: Upload sessions (AZ-4670).

## Acceptance Criteria

**AC-1: Outside**
Given a private file and its current revision
When an editor saves with that revision or into a private folder
Then the entry is refused and the file is unchanged

**AC-2: Author**
Given a file in the share
When an editor saves, then the owner saves
Then the first revision names the editor, the second nobody

**AC-3: Revival**
Given deleted folders below and at the top
When an editor saves a file below them
Then folders below the top come back; with the top deleted the entry is refused

**AC-4: Quota**
Given an editor's save with a reservation of the owner
When it commits
Then the owner's usage grows, the reservation is released and the editor's own usage is unchanged
(corrected 2026-12-16: the limit itself is checked when an upload starts, AZ-4670 AC-6)

**AC-5: Ended share**
Given a scope opened before the end
When a commit runs after it
Then refused, nothing is stored

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: a member's access to another account's files depends on this code (ADR-020) | Security audit | open | High |
