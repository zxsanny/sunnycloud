---
order: 824
origin: operator
depends_on: [AZ-4496]
---
# Team spaces: desktop index keeps a cursor per tree

**Task**: AZ-4497_daemon_index_per_tree
**Name**: Index per tree
**Description**: The local index stores the tree of each pair and one feed cursor per tree, migrating existing indexes without a resync
**Complexity**: 5 points
**Dependencies**: AZ-4496_sync_core_space_trees
**Component**: 14 desktop_daemon
**Tracker**: AZ-4497
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n24

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

The local index holds one cursor per account.

## Outcome

- Each pair names its tree.
- An existing index upgrades in place and keeps its position.
- No tokens are added to the index.

## Scope

### Included
- Index migration and store
- IPC schema fields for the tree

### Excluded
- Feed loops
- Access states

## Acceptance Criteria

**AC-1: Upgrade**
Given an index with synced pairs
When the new daemon opens it
Then pairs keep their state and personal cursor and send nothing

**AC-2: Separate cursors**
Given pairs in two trees
When each advances
Then neither moves the other

**AC-3: Newer index**
Given an older daemon
When that actor opens the upgraded index
Then it refuses and offers a rebuild

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Upgrade | Pairs keep their state and personal cursor and send nothing |
| AC-2 | Separate cursors | Neither moves the other |
| AC-3 | Newer index | It refuses and offers a rebuild |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Forward-only migrations.

## Risks & Mitigation

**Risk 1: Data loss on migration**
- *Risk*: pairs lose their entries
- *Mitigation*: a rebuild runs the first-sync merge, which deletes nothing

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
