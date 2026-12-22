---
order: 814
origin: operator
depends_on: [AZ-4476, AZ-4479]
---
# Team spaces: storage limit and usage of a space

**Task**: AZ-4487_space_quota_admin
**Name**: Space quota
**Description**: An admin sets a space's storage limit and sees its usage; nothing is charged to members
**Complexity**: 3 points
**Dependencies**: AZ-4476_identity_space_membership, AZ-4479_tree_space_writes
**Component**: 07a quota, 07 admin
**Tracker**: AZ-4487
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n14

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Limits and usage are managed for people only.

## Outcome

- A space has its own limit, defaulting to the installation default.
- Usage and drift checks include spaces.

## Scope

### Included
- Set limit and read usage
- Recompute and drift report over spaces

### Excluded
- Billing

## Acceptance Criteria

**AC-1: Members not charged**
Given a writer
When that actor uploads into a space
Then their own usage does not change

**AC-2: Lowered limit**
Given a limit set below current usage
When a new upload starts
Then it is refused and existing files stay

**AC-3: Drift**
Given usage of a space
When that actor is recomputed
Then it equals the sum of its live current revisions

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Members not charged | Their own usage does not change |
| AC-2 | Lowered limit | It is refused and existing files stay |
| AC-3 | Drift | It equals the sum of its live current revisions |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- The existing ledger is reused.

## Risks & Mitigation

**Risk 1: Disk filled by spaces**
- *Risk*: many spaces each with the default limit
- *Mitigation*: the free-space floor still applies

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
