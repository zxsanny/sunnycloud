---
order: 813
origin: operator
depends_on: [AZ-4476, AZ-4484]
---
# Team spaces: deleting a person keeps space content; deleting a space is explicit

**Task**: AZ-4486_admin_space_lifecycle
**Name**: Space lifecycle
**Description**: Account deletion removes only memberships and the person's links from spaces; an admin deletes a space explicitly through the existing erase loop; a space without members stays
**Complexity**: 5 points
**Dependencies**: AZ-4476_identity_space_membership, AZ-4484_sharing_space_links
**Component**: 07 admin
**Tracker**: AZ-4486
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n13

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Account deletion erases everything an account owns and knows nothing about shared content.

## Outcome

- Deleting a person leaves every space file readable by the other members.
- A space with no members stays and is shown to the admin.
- Deleting a space needs a typed confirmation and finishes like an account deletion.

## Scope

### Included
- Membership removal in account deletion
- Space deletion through the erase hooks
- List of spaces without members

### Excluded
- Restoring a deleted space

## Acceptance Criteria

**AC-1: Only writer deleted**
Given a space whose only writer deletes their account
When deletion finishes
Then every space file remains

**AC-2: Own data gone**
Given the same person
When deletion finishes
Then their personal tree, sessions and links are gone as before

**AC-3: Memberless**
Given a space with no members
When janitors run
Then nothing in it is purged

**AC-4: Space deletion**
Given an admin confirms by typing the space name
When the erase loop finishes
Then no node, blob, link or membership of the space remains, within 15 min

**AC-5: Resumable**
Given the server stops during a space deletion
When it restarts
Then the deletion completes

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Only writer deleted | Every space file remains |
| AC-2 | Own data gone | Their personal tree, sessions and links are gone as before |
| AC-3 | Memberless | Nothing in it is purged |
| AC-4 | Space deletion | No node, blob, link or membership of the space remains, within 15 min |
| AC-5 | Resumable | The deletion completes |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Erase batches stay short and restart-safe.

## Risks & Mitigation

**Risk 1: Wrong target erased**
- *Risk*: a person and a space confused
- *Mitigation*: the two deletions are separate operations that refuse the other kind

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: space deletion is irreversible | Owner | open | High |
