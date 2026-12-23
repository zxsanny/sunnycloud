---
order: 810
origin: operator
depends_on: [AZ-4482]
---
# Team spaces: held reads counted per person and tree

**Task**: AZ-4483_feed_space_hold_cap
**Name**: Hold cap per tree
**Description**: The hold cap counts per person and tree, with a bounded number of spaces per person
**Complexity**: 2 points
**Dependencies**: AZ-4482_feed_space_reads
**Component**: 05 sync_feed
**Tracker**: AZ-4483
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n10

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

A person may hold four reads in total, so a personal tree plus four spaces would be refused.

## Outcome

- One device with a personal tree and the maximum number of spaces holds all its reads.
- The total per person stays bounded.

## Scope

### Included
- Hold counting
- Limit of spaces per member (proposed 8)

### Excluded
- Load measurement (performance tests are parked, owner 2026-12-02)

## Acceptance Criteria

**AC-1: All trees held**
Given a member of 8 spaces
When holds one read per tree
Then none is refused

**AC-2: Per-tree cap**
Given one tree
When that actor is held more often than the per-tree cap
Then the excess is refused with a retry hint

**AC-3: Space limit**
Given a member of 8 spaces
When that actor is added to a ninth
Then it is refused with a clear reason

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | All trees held | None is refused |
| AC-2 | Per-tree cap | The excess is refused with a retry hint |
| AC-3 | Space limit | It is refused with a clear reason |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Refusals keep the existing wire code and retry header.

## Risks & Mitigation

**Risk 1: Server load**
- *Risk*: many devices each holding many reads
- *Mitigation*: bounded by the two caps; measure before raising them

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Long-poll load with several holds per device is not measured against AC-1 | Owner | open | Medium |
