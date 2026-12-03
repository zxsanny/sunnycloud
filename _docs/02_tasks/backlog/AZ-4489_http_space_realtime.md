---
order: 816
origin: operator
depends_on: [AZ-4488, AZ-4482]
---
# Team spaces: live updates of the viewed space

**Task**: AZ-4489_http_space_realtime
**Name**: Space realtime
**Description**: The realtime channel carries the changes of the tree being viewed and stops within 5 s of removal
**Complexity**: 3 points
**Dependencies**: AZ-4488_http_space_routes, AZ-4482_feed_space_reads
**Component**: 11 http_api
**Tracker**: AZ-4489
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n16

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

The realtime channel pushes only the caller's own tree.

## Outcome

- A client viewing a space receives its changes as pushed data.
- Removal ends the stream within 5 s.

## Scope

### Included
- Tree selection on the channel
- Revalidation of membership

### Excluded
- Streaming many trees on one connection

## Acceptance Criteria

**AC-1: Push**
Given two members viewing a space
When one changes a file
Then the other receives the change without reload

**AC-2: Removal**
Given an open channel on a space
When the member is removed
Then no space data is sent after 5 s

**AC-3: Old client**
Given a client that selects no tree
When that actor connects
Then it gets its personal tree as before

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Push | The other receives the change without reload |
| AC-2 | Removal | No space data is sent after 5 s |
| AC-3 | Old client | It gets its personal tree as before |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- No polling between server and clients.

## Risks & Mitigation

**Risk 1: Frame format change breaks clients**
- *Risk*: a new field consumed strictly
- *Mitigation*: version the protocol as its contract requires

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
