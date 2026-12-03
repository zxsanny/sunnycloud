---
order: 819
origin: operator
depends_on: [AZ-4491]
---
# Team spaces: access matrix with non-member and reader

**Task**: AZ-4492_space_access_matrix
**Name**: Space access matrix
**Description**: The cross-account matrix of AC-59 covers every space operation and id parameter with a non-member and a reader, and fails when a new operation is not covered
**Complexity**: 5 points
**Dependencies**: AZ-4491_space_server_wiring
**Component**: 11 http_api (authorization tests)
**Tracker**: AZ-4492
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n19

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

The matrix knows two accounts and no roles, so a hole in a space would go unnoticed.

## Outcome

- Every space operation is called by a non-member and by a reader.
- A new uncovered operation fails the build.

## Scope

### Included
- Matrix actors, cases and coverage rule
- Cases for removed members and disabled people

### Excluded
- Load and performance tests

## Acceptance Criteria

**AC-1: Non-member**
Given all space operations and ids
When a non-member calls them
Then 0 succeed

**AC-2: Reader**
Given all writing operations
When a reader calls them
Then 0 succeed

**AC-3: Mixed ids**
Given an id of another space or personal tree
When that actor is passed inside a space the caller belongs to
Then not found

**AC-4: Coverage**
Given a new space operation without a case
When the build runs
Then it fails

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Non-member | 0 succeed |
| AC-2 | Reader | 0 succeed |
| AC-3 | Mixed ids | Not found |
| AC-4 | Coverage | It fails |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- This is authorization logic, the product's own; extend the existing matrix, add no new harness.

## Risks & Mitigation

**Risk 1: False confidence**
- *Risk*: a case that passes because setup failed
- *Mitigation*: each refusal case has a succeeding counterpart

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: audit scope for ADR-018 | Security audit | open | High |
