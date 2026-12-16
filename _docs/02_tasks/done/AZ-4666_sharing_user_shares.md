---
order: 841
origin: operator
depends_on: [AZ-4665]
---
# Sharing with users: the sharing table, its service and the guard a write holds

**Task**: AZ-4666_sharing_user_shares
**Name**: The sharing table, its service and the guard a write holds
**Complexity**: 5 points
**Dependencies**: AZ-4665_user_sharing_contract
**Component**: 06 sharing
**Tracker**: AZ-4666
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

No record says that a user may open an item of another account.

## Outcome

- `node_shares` with row-level security, and `UserShareService` and `ShareGuard` as in the contract.
- Each grant, role change and end is audited with ids only.
- Deleting either account removes the shares it owns or receives.

Excluded: HTTP routes; finding people; checks inside the tree.

## Acceptance Criteria

**AC-1: Grant and change**
Given a live folder and an active user
When the owner grants viewer, then editor
Then one row exists with the role editor, and both steps are audited

**AC-2: Refused targets**
Given the root, a vault node, a gone node, another account's node, an unknown, inactive or own user id
When the owner grants
Then each is refused as the contract says and no row is written

**AC-3: Open**
Given a share
When its member, another user and the owner open it
Then only the member gets the scope; the others get the answer for a random id, as the member does after the end

**AC-4: End or leave**
Given an open share
When the owner ends it, or the member leaves
Then the row is gone and repeating it succeeds

**AC-5: Guard**
Given a transaction that holds the share
When the owner ends the share meanwhile
Then the end waits for the transaction; a later write gets `Ended`, and `ReadOnly` after a change to viewer

**AC-6: Account erase**
Given shares given and received by an account
When its erase batch runs
Then none is left and other shares stay

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: a member's access to another account's files depends on this code (ADR-020) | Security audit | open | High |
