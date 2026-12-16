---
order: 851
origin: operator
depends_on: [AZ-4675]
---
# Sharing with users: access matrix with a person who holds one share

**Task**: AZ-4676_shared_access_matrix
**Name**: Access matrix with a person who holds one share
**Complexity**: 3 points
**Dependencies**: AZ-4675_server_user_sharing_wiring
**Component**: 11 http api
**Tracker**: AZ-4676
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

The matrix of AC-59 knows two accounts without any share.

## Outcome

- A third actor who holds one share calls every operation with ids outside it.

Excluded: Performance.

## Acceptance Criteria

**AC-1: Outside**
Given a member of one share
When every operation and id parameter is tried with the owner's private ids, also in the body
Then every answer is 404 and nothing changes

**AC-2: New routes**
Given a new route without a case
When the checks run
Then they fail

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
