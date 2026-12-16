---
order: 847
origin: operator
depends_on: [AZ-4667, AZ-4671]
---
# Sharing with users: API to open and change shared items

**Task**: AZ-4672_http_received_shares
**Name**: API to open and change shared items
**Complexity**: 5 points
**Dependencies**: AZ-4667_tree_shared_scope, AZ-4671_http_share_management
**Component**: 11 http api
**Tracker**: AZ-4672
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

A member has no way to reach the shared item.

## Outcome

- Nodes, children, content and thumbnails under `/received-shares/{share_id}`, with the content rules of AC-47.

Excluded: Uploads (AZ-4673).

## Acceptance Criteria

**AC-1: Open**
Given a shared folder
When the member lists it and downloads a file and its thumbnail
Then the answers equal the owner's, without the parent of the top

**AC-2: Content rules**
Given a shared HTML file
When it is opened
Then it is served as an attachment, as on the personal route

**AC-3: Ended**
Given an ended share
When any route is called
Then 404, equal to a random id

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: a member's access to another account's files depends on this code (ADR-020) | Security audit | open | High |
