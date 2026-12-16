---
order: 846
origin: operator
depends_on: [AZ-4666, AZ-4669]
---
# Sharing with users: API to share, list, end and find people

**Task**: AZ-4671_http_share_management
**Name**: API to share, list, end and find people
**Complexity**: 3 points
**Dependencies**: AZ-4666_sharing_user_shares, AZ-4669_identity_people_lookup
**Component**: 11 http api
**Tracker**: AZ-4671
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

The service has no routes.

## Outcome

- The management routes of the contract, session only, in the OpenAPI document.

Excluded: Opening shared items.

## Acceptance Criteria

**AC-1: Routes**
Given a session and a device token
When each route is called
Then the session is served and the device token gets 403

**AC-2: Errors**
Given each refusal of the service
When it is answered
Then the status and code of the contract

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
