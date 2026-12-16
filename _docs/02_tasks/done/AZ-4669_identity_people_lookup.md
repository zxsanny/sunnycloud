---
order: 844
origin: operator
depends_on: [AZ-4665]
---
# Sharing with users: find active users by a part of their name

**Task**: AZ-4669_identity_people_lookup
**Name**: Find active users by a part of their name
**Complexity**: 2 points
**Dependencies**: AZ-4665_user_sharing_contract
**Component**: 01 identity
**Tracker**: AZ-4669
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

Only admins can see who else has an account, so an owner cannot pick a person.

## Outcome

- A signed-in user finds active users by name; the answer holds id and name only, at most 20.

Excluded: HTTP route.

## Acceptance Criteria

**AC-1: Lookup**
Given active and inactive users
When a user searches a part of a name in any case
Then active users match, the caller and inactive ones do not

**AC-2: Minimal answer**
Given a user with an email
When the lookup finds them
Then no email, role or date is returned

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
