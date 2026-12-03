---
order: 825
origin: operator
depends_on: [AZ-4497, AZ-4483]
---
# Team spaces: desktop follows the changes of every paired tree

**Task**: AZ-4498_daemon_feeds_per_tree
**Name**: Feeds per tree
**Description**: The daemon holds one feed per paired tree and applies each independently
**Complexity**: 3 points
**Dependencies**: AZ-4497_daemon_index_per_tree, AZ-4483_feed_space_hold_cap
**Component**: 14 desktop_daemon
**Tracker**: AZ-4498
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n25

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

The daemon runs one feed loop.

## Outcome

- A change in a paired space reaches the device within the sync time of personal files (AC-5).
- A failing or resyncing tree does not stall the others.

## Scope

### Included
- Feed loops and cursor saving per tree

### Excluded
- Access states (next task)

## Acceptance Criteria

**AC-1: Both flow**
Given pairs in a personal tree and a space
When both change
Then both apply

**AC-2: Isolation**
Given one tree needs a resync
When others change
Then they keep applying

**AC-3: Across trees**
Given a folder moved by the user from a personal pair to a space pair
When it syncs
Then it is a create in the space and a delete in the personal tree, the delete only after the create is committed

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Both flow | Both apply |
| AC-2 | Isolation | They keep applying |
| AC-3 | Across trees | It is a create in the space and a delete in the personal tree, the delete only after the create is committed |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- The cursor is saved only after applying.

## Risks & Mitigation

**Risk 1: Delete before copy**
- *Risk*: a cross-tree move interrupted
- *Mitigation*: the delete waits for the committed create

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
