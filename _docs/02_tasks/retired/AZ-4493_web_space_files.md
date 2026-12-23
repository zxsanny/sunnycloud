---
order: 820
origin: operator
depends_on: [AZ-4491]
---
# Team spaces: browse and change a space in the web app

**Task**: AZ-4493_web_space_files
**Name**: Web space files
**Description**: Members see their spaces beside their own files and work in them; readers see no controls that would be refused
**Complexity**: 5 points
**Dependencies**: AZ-4491_space_server_wiring
**Component**: 16 web_app
**Tracker**: AZ-4493
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n20

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

The web app shows one tree.

## Outcome

- Spaces are listed beside the personal files.
- A writer does everything they can do in their own files, except vaults.
- A reader can browse and download only.
- Losing access shows a clear message and leaves the space.

## Scope

### Included
- Space navigation
- Reader state
- Access-lost state
- Link dialog for writers

### Excluded
- Uploads and live updates (transfers task)
- Admin pages

## Acceptance Criteria

**AC-1: Listed**
Given a member of two spaces
When that actor signs in
Then both appear with their names

**AC-2: Reader**
Given a reader
When that actor opens a space
Then no create, rename, delete or upload control is offered

**AC-3: Removed while viewing**
Given an open space
When the member is removed
Then the app says access ended and returns to personal files

**AC-4: No mix-up**
Given personal files and a space
When the user switches between them
Then no listing or selection carries over

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Listed | Both appear with their names |
| AC-2 | Reader | No create, rename, delete or upload control is offered |
| AC-3 | Removed while viewing | The app says access ended and returns to personal files |
| AC-4 | No mix-up | No listing or selection carries over |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Accessibility as for the existing file page.

## Risks & Mitigation

**Risk 1: Acting in the wrong tree**
- *Risk*: state kept across a switch
- *Mitigation*: the tree is part of every address and request

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
