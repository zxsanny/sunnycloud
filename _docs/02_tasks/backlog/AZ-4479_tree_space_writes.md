---
order: 806
origin: operator
depends_on: [AZ-4478, AZ-4477]
---
# Team spaces: tree writes recheck the role and record the author

**Task**: AZ-4479_tree_space_writes
**Name**: Space tree writes
**Description**: Every tree write in a space rechecks the writer's role in its own transaction and stores who made each revision
**Complexity**: 5 points
**Dependencies**: AZ-4478_space_actor_ports, AZ-4477_identity_space_gate
**Component**: 02 tree
**Tracker**: AZ-4479
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n06

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Tree changes check only that the account is active and never record which person made them.

## Outcome

- Create, rename, move, delete and commit in a space require a writer at commit time.
- Each revision stores the person who committed it; older revisions show none.
- Conflict copies and quota deltas work in a space as in a personal tree.

## Scope

### Included
- Role recheck on every write path
- Author on revisions
- Space vault creation refused at the tree boundary

### Excluded
- Version history, trash
- Moving nodes between trees

## Acceptance Criteria

**AC-1: Reader writes**
Given a reader
When that actor tries each write operation
Then all are refused and nothing changes

**AC-2: Removed mid-batch**
Given a writer removed before their batch commits
When the batch commits
Then it is refused as a whole

**AC-3: Author**
Given two writers
When each commits a file
Then each revision names its own author

**AC-4: Concurrent edit**
Given two writers edit one file from the same base
When both commit
Then the later wins and the earlier is kept as a conflict copy

**AC-5: Across trees**
Given a node of a personal tree
When that actor is given as a parent or target inside a space
Then the answer is not found

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Reader writes | All are refused and nothing changes |
| AC-2 | Removed mid-batch | It is refused as a whole |
| AC-3 | Author | Each revision names its own author |
| AC-4 | Concurrent edit | The later wins and the earlier is kept as a conflict copy |
| AC-5 | Across trees | The answer is not found |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- The feed stamp stays the last statement of the commit transaction.

## Risks & Mitigation

**Risk 1: A write path misses the recheck**
- *Risk*: operations outside the commit transaction
- *Mitigation*: list every mutating port and test each with a reader

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
