---
order: 822
origin: operator
depends_on: [AZ-4493, AZ-4488]
---
# Team spaces: admin page for spaces and members

**Task**: AZ-4495_web_space_admin
**Name**: Web space administration
**Description**: An admin creates spaces, sets limits, manages members and deletes a space with typed confirmation
**Complexity**: 3 points
**Dependencies**: AZ-4493_web_space_files, AZ-4488_http_space_routes
**Component**: 16 web_app
**Tracker**: AZ-4495
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n22

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Spaces can only be managed through the API.

## Outcome

- Create, rename and limit a space; add, re-role and remove members.
- Spaces without members are marked.
- Deletion asks for the space name.

## Scope

### Included
- Admin tab for spaces

### Excluded
- Member self-service

## Acceptance Criteria

**AC-1: Manage**
Given an admin
When that actor creates a space and adds a reader
Then both are shown and take effect

**AC-2: Confirm delete**
Given a space
When the typed name does not match
Then nothing is deleted

**AC-3: Non-admin**
Given a normal user
When that actor opens the admin address
Then it is refused

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Manage | Both are shown and take effect |
| AC-2 | Confirm delete | Nothing is deleted |
| AC-3 | Non-admin | It is refused |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Follows the existing admin page.

## Risks & Mitigation

**Risk 1: Accidental exposure**
- *Risk*: the wrong person added
- *Mitigation*: show name and sign-in provider before adding

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
