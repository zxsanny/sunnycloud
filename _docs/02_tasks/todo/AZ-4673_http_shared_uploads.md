---
order: 848
origin: operator
depends_on: [AZ-4670, AZ-4672]
---
# Sharing with users: API to upload into a shared folder

**Task**: AZ-4673_http_shared_uploads
**Name**: API to upload into a shared folder
**Complexity**: 3 points
**Dependencies**: AZ-4670_transfer_shared_uploads, AZ-4672_http_received_shares
**Component**: 11 http api
**Tracker**: AZ-4673
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

Uploads exist for a person's own tree only.

## Outcome

- The upload and commit routes under `/received-shares/{share_id}`.

Excluded: Web.

## Acceptance Criteria

**AC-1: Upload**
Given an editor
When a small and a large file are uploaded
Then both are stored in the owner's tree under the editor's name

**AC-2: Viewer**
Given a viewer
When any upload route is called
Then 403

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
