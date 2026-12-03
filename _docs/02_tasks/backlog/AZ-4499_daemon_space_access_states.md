---
order: 826
origin: operator
depends_on: [AZ-4498]
---
# Team spaces: desktop never deletes on lost or read-only access

**Task**: AZ-4499_daemon_space_access_states
**Name**: Access states
**Description**: Lost access pauses the pair and keeps every local file; a reader's local edits are kept and reported; renewed access runs a first-sync merge
**Complexity**: 5 points
**Dependencies**: AZ-4498_daemon_feeds_per_tree
**Component**: 14 desktop_daemon
**Tracker**: AZ-4499
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n26

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

A daemon that reads lost access as an empty server folder would delete the user's files.

## Outcome

- Access lost: the pair stops, sends and applies nothing, and says why.
- A reader's local edits and new files stay on disk and are reported once, without retry loops; local deletes are downloaded again.
- Access regained: first-sync merge, never a replay of the old cursor.

## Scope

### Included
- Pair states
- Messages to tray and settings
- Merge on return

### Excluded
- Removing local copies on access loss

## Acceptance Criteria

**AC-1: Lost access**
Given a synced space pair
When the member is removed or the space deleted
Then 0 local files are deleted or changed and 0 changes are sent

**AC-2: Reader edit**
Given a reader edits a synced file
When the daemon sees it
Then the edit stays, is reported, and is not retried in a loop

**AC-3: Reader delete**
Given a reader deletes a synced file
When the daemon sees it
Then the file is downloaded again

**AC-4: Return**
Given access lost while the server tree changed
When the member is added again
Then a first-sync merge runs and nothing is deleted by it

**AC-5: Restart**
Given a pair in access lost
When the daemon restarts
Then the state persists

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Lost access | 0 local files are deleted or changed and 0 changes are sent |
| AC-2 | Reader edit | The edit stays, is reported, and is not retried in a loop |
| AC-3 | Reader delete | The file is downloaded again |
| AC-4 | Return | A first-sync merge runs and nothing is deleted by it |
| AC-5 | Restart | The state persists |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Deletes go through the delete guard in every state.

## Risks & Mitigation

**Risk 1: Mass local loss**
- *Risk*: a bug treats access loss as deletion
- *Mitigation*: access lost is a typed state tested with a full pair

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: data-loss path on the user's device | Security audit | open | High |
