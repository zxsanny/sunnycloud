---
order: 849
origin: operator
depends_on: [AZ-4672]
---
# Sharing with users: live updates of an open shared folder

**Task**: AZ-4674_realtime_shared_folder
**Name**: Live updates of an open shared folder
**Complexity**: 5 points
**Dependencies**: AZ-4672_http_received_shares
**Component**: 11 http api, 05 sync feed
**Tracker**: AZ-4674
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

Changes are pushed to the owner only; a member's open page would go stale.

## Outcome

- An open share gets pushed changes of its reach only, over the existing web socket.
- The frames tell nothing about other items of the owner.

Excluded: Desktop and phones.

## Acceptance Criteria

**AC-1: Pushed**
Given an open shared folder
When the owner adds, changes and deletes files in it
Then the member receives each within 2 s

**AC-2: Nothing else**
Given the owner changes a private file
When frames are recorded
Then none names it, its id or its name

**AC-3: Moved out**
Given an item is moved out
When the member's page is open
Then it receives a removal of that item and nothing about its new place

**AC-4: Ended**
Given the share ends
When the page is open
Then pushes stop within 5 s

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: a member's access to another account's files depends on this code (ADR-020) | Security audit | open | High |
