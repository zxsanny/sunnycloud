---
order: 823
origin: operator
depends_on: [AZ-4491]
---
# Team spaces: sync core works against a chosen tree

**Task**: AZ-4496_sync_core_space_trees
**Name**: Sync core trees
**Description**: The shared client core runs listing, transfers and the feed against a personal tree or a space, with typed forbidden and access-lost outcomes
**Complexity**: 5 points
**Dependencies**: AZ-4491_space_server_wiring
**Component**: 13 sync_core
**Tracker**: AZ-4496
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n23

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

The client core assumes one tree per signed-in account.

## Outcome

- Every sync operation takes the tree.
- A reader's refused write and a lost access are distinct typed outcomes, never reported as deleted files.
- Bindings for existing callers are updated; Android behaviour is unchanged.

## Scope

### Included
- Tree addressing
- List of my spaces
- Typed outcomes
- Bindings

### Excluded
- Daemon state (daemon tasks)
- Android space browsing

## Acceptance Criteria

**AC-1: Addressed**
Given a space
When the client lists and uploads
Then requests go to that space only

**AC-2: Lost access**
Given a removed member
When any operation runs
Then the outcome is access lost, not not-found or empty

**AC-3: Reader**
Given a reader's write
When it runs
Then the outcome is forbidden

**AC-4: Personal unchanged**
Given existing callers
When they run
Then behaviour is the same

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Addressed | Requests go to that space only |
| AC-2 | Lost access | The outcome is access lost, not not-found or empty |
| AC-3 | Reader | The outcome is forbidden |
| AC-4 | Personal unchanged | Behaviour is the same |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- One upload implementation for all clients (ADR-013).

## Risks & Mitigation

**Risk 1: Not-found read as deletion**
- *Risk*: the server answers a non-member with not found
- *Mitigation*: the client confirms membership before treating a tree's content as gone

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |

## Contract

This task implements or consumes the contract at `_docs/02_document/contracts/01_identity/spaces.md`.
Consumers read that file, not this task spec.
