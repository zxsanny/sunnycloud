---
order: 803
origin: operator
depends_on: [AZ-4475]
---
# Team spaces: create spaces and manage readers and writers

**Task**: AZ-4476_identity_space_membership
**Name**: Space membership
**Description**: An admin creates a space with its own root, feed and quota, and adds, changes and removes members, with an audit trail
**Complexity**: 3 points
**Dependencies**: AZ-4475_identity_space_accounts
**Component**: 01 identity
**Tracker**: AZ-4476
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n03

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

There is no way to create a shared tree or say who belongs to it.

## Outcome

- Creating a space gives it a root folder, a feed and a quota row in one transaction, as a person's account gets them.
- An admin adds, re-roles, lists and removes members; each change is audited with ids only.

## Scope

### Included
- Create, list and rename a space
- Add, re-role, remove and list members
- Audit events

### Excluded
- Deleting a space (lifecycle task)
- HTTP routes

## Acceptance Criteria

**AC-1: Complete creation**
Given an admin
When that actor creates a space
Then root, feed and quota exist, or nothing does

**AC-2: Roles**
Given a member
When that actor is added, changed to reader, then removed
Then each state is stored and audited with the acting admin

**AC-3: Admins only**
Given a non-admin
When that actor tries any of these
Then it is refused

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Complete creation | Root, feed and quota exist, or nothing does |
| AC-2 | Roles | Each state is stored and audited with the acting admin |
| AC-3 | Admins only | It is refused |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Creation uses the same lifecycle hooks as a person's account.

## Risks & Mitigation

**Risk 1: An admin adds themselves to read content**
- *Risk*: no technical barrier exists
- *Mitigation*: every membership change is audited

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
