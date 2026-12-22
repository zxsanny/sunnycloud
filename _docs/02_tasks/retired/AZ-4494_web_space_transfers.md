---
order: 821
origin: operator
depends_on: [AZ-4493]
---
# Team spaces: web uploads and live changes in a space

**Task**: AZ-4494_web_space_transfers
**Name**: Web space transfers
**Description**: Uploads, resume, downloads and live updates work in a space
**Complexity**: 2 points
**Dependencies**: AZ-4493_web_space_files
**Component**: 16 web_app
**Tracker**: AZ-4494
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n21

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Transfers and the live channel address the personal tree.

## Outcome

- Uploads and downloads run in a space and resume after a reload.
- Changes by others appear without reload.

## Scope

### Included
- Transfer addressing
- Live updates for the viewed space

### Excluded
- Background uploads for spaces not open

## Acceptance Criteria

**AC-1: Resume**
Given an interrupted upload into a space
When the file is selected again
Then it resumes in the same space

**AC-2: Live**
Given another member adds a file
When the space is open
Then it appears without reload

**AC-3: Full space**
Given a space at its limit
When an upload starts
Then the message names the space's storage, not the user's

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Resume | It resumes in the same space |
| AC-2 | Live | It appears without reload |
| AC-3 | Full space | The message names the space's storage, not the user's |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- One upload implementation.

## Risks & Mitigation

**Risk 1: Resume into the wrong tree**
- *Risk*: keys without the tree
- *Mitigation*: the resume key includes the tree

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
