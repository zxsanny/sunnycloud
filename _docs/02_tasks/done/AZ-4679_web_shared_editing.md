---
order: 854
origin: operator
depends_on: [AZ-4678]
---
# Sharing with users: editing and uploading in a shared folder in the web app

**Task**: AZ-4679_web_shared_editing
**Name**: Editing and uploading in a shared folder in the web app
**Complexity**: 5 points
**Dependencies**: AZ-4678_web_shared_with_me
**Component**: 16 web app
**Tracker**: AZ-4679
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

An editor can only view in the web app.

## Outcome

- Upload, new folder, rename, move, delete and the text editor work in a shared folder.

Excluded: Phones and desktop.

## Acceptance Criteria

**AC-1: Edit**
Given an editor
When each action is used below the shared folder
Then it works and the owner sees it live

**AC-2: Own files warning**
Given an owner
When a private item is moved into a shared folder
Then the dialog says who will see it

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: a file picked for a stopped upload, or dropped, must not reach a folder other people see by accident (D7, D8 in `user-sharing/decisions.md`) | Security audit | open | Medium |
