---
order: 852
origin: operator
depends_on: [AZ-4671]
---
# Sharing with users: people in the share dialog

**Task**: AZ-4677_web_share_people
**Name**: People in the share dialog
**Complexity**: 3 points
**Dependencies**: AZ-4671_http_share_management
**Component**: 16 web app
**Tracker**: AZ-4677
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

The dialog offers links to files only.

## Outcome

- The dialog shares a file or folder with a person picked by name, lists who has access, changes the role and ends it.
- It says that an editor's deletion is final and that the files go with the owner's account.

Excluded: Shared with me.

## Acceptance Criteria

**AC-1: Share**
Given a folder
When a person is picked as "can edit"
Then they are listed with that role

**AC-2: Change and end**
Given a listed person
When the role is changed, then access removed
Then the list shows each state

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
