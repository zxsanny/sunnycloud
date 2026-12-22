---
order: 827
origin: operator
depends_on: [AZ-4499]
---
# Team spaces: pair a local folder with a space folder in settings

**Task**: AZ-4500_settings_pair_space
**Name**: Pair a space folder
**Description**: The settings window offers the user's spaces when pairing a folder and shows role and access state
**Complexity**: 3 points
**Dependencies**: AZ-4499_daemon_space_access_states
**Component**: 15 desktop_settings
**Tracker**: AZ-4500
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n27

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Pairing offers only personal folders.

## Outcome

- A user picks a personal folder or a space folder as the server side of a pair.
- Read-only and access-lost pairs are clearly marked.

## Scope

### Included
- Pair picker
- Role and state display

### Excluded
- Space administration in the desktop app

## Acceptance Criteria

**AC-1: Pick**
Given a member of a space
When that actor adds a pair
Then the space's folders can be chosen

**AC-2: Reader**
Given a space where the user reads
When that actor is paired
Then the window says local changes will not be uploaded

**AC-3: Lost**
Given an access-lost pair
When that actor is shown
Then it explains that local files were kept and offers removal of the pair

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Pick | The space's folders can be chosen |
| AC-2 | Reader | The window says local changes will not be uploaded |
| AC-3 | Lost | It explains that local files were kept and offers removal of the pair |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Local folders are chosen with the operating system's native dialog (AC-17).

## Risks & Mitigation

**Risk 1: Confusing trees**
- *Risk*: same folder names in two trees
- *Mitigation*: show the tree name with every server path

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
