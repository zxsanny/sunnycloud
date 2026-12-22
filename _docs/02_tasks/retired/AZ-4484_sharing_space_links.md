---
order: 811
origin: operator
depends_on: [AZ-4477]
---
# Team spaces: share links in a space, revoked when their maker is removed

**Task**: AZ-4484_sharing_space_links
**Name**: Links in a space
**Description**: Writers create public links to space files; a removed member's links stop working
**Complexity**: 3 points
**Dependencies**: AZ-4477_identity_space_gate
**Component**: 06 sharing
**Tracker**: AZ-4484
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n11

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Links belong to one account and do not record who made them.

## Outcome

- Writers create, list and revoke links in a space; readers cannot create them.
- Each link records its maker; removing the maker revokes it within 5 s.

## Scope

### Included
- Maker on links
- Role rules
- Revocation on removal

### Excluded
- Folder links

## Acceptance Criteria

**AC-1: Reader**
Given a reader
When that actor creates a link
Then it is refused

**AC-2: Maker removed**
Given a link made by a writer
When that writer is removed or their account deleted
Then the link answers as missing within 5 s

**AC-3: Others stay**
Given links of other members
When one member is removed
Then they keep working

**AC-4: Uniform answers**
Given a revoked space link
When that actor is opened
Then the answer equals that of a missing link

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Reader | It is refused |
| AC-2 | Maker removed | The link answers as missing within 5 s |
| AC-3 | Others stay | They keep working |
| AC-4 | Uniform answers | The answer equals that of a missing link |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Existing personal links keep working without a maker.

## Risks & Mitigation

**Risk 1: Link outlives access**
- *Risk*: revocation missed
- *Mitigation*: removal and revocation are one operation or retried until done

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
