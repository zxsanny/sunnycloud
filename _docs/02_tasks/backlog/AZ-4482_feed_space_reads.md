---
order: 809
origin: operator
depends_on: [AZ-4477]
---
# Team spaces: change feed of a space, ended within 5 s of removal

**Task**: AZ-4482_feed_space_reads
**Name**: Space feed reads
**Description**: A member reads and holds the change feed of a space with its own cursor, and loses it within 5 s of removal
**Complexity**: 3 points
**Dependencies**: AZ-4477_identity_space_gate
**Component**: 05 sync_feed
**Tracker**: AZ-4482
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n09

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

The feed reads only the caller's own account.

## Outcome

- Each tree has its own cursor and the existing resync rules.
- A held read ends within 5 s when the session or the membership ends.

## Scope

### Included
- Tree-addressed read and head
- Revalidation of membership while parked

### Excluded
- Hold counting (hold-cap task)
- Merging several feeds into one

## Acceptance Criteria

**AC-1: Member sees changes**
Given two members
When one commits
Then the other's held read returns the change

**AC-2: Removal ends hold**
Given a held read
When the member is removed
Then it ends within 5 s with no space data

**AC-3: Resync**
Given a cursor below the space's purge horizon or from an older epoch
When it is read
Then the answer is resync required

**AC-4: Personal untouched**
Given a personal cursor
When changes happen in a space
Then it does not move

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Member sees changes | The other's held read returns the change |
| AC-2 | Removal ends hold | It ends within 5 s with no space data |
| AC-3 | Resync | The answer is resync required |
| AC-4 | Personal untouched | It does not move |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- No database connection is held while parked.

## Risks & Mitigation

**Risk 1: Lost wake**
- *Risk*: the notifier misses a change
- *Mitigation*: the existing safety recheck covers it

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
