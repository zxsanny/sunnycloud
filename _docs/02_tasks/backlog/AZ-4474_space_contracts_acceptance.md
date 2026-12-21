---
status: blocked
blocked_on: replaced (D56 A, 2026-12-21): queue item team-folders-on-sharing retires AZ-4474..4500
order: 801
origin: operator
depends_on: [AZ-3668, AZ-3669, AZ-3670, AZ-3671, AZ-3672, AZ-3673, AZ-3674, AZ-3881, AZ-3882, AZ-3883, AZ-3884, AZ-3886, AZ-3893, AZ-3894, AZ-3895, AZ-3896, AZ-3897, AZ-3898, AZ-3899, AZ-3900, AZ-3901, AZ-3902, AZ-3904, AZ-3905, AZ-3906, AZ-3907, AZ-3909, AZ-3910, AZ-3912, AZ-3915, AZ-3917, AZ-3918, AZ-3919, AZ-3920, AZ-3921, AZ-3940, AZ-3974, AZ-3975, AZ-3976, AZ-3977, AZ-3978, AZ-3979, AZ-3980, AZ-3981, AZ-3982, AZ-3987, AZ-3988, AZ-3993, AZ-3994, AZ-3995, AZ-3996, AZ-3998, AZ-3999, AZ-4001, AZ-4003, AZ-4019, AZ-4403]
---
# Team spaces: acceptance criteria, contract and component documents

**Task**: AZ-4474_space_contracts_acceptance
**Name**: Space acceptance and contract
**Description**: Fix the project acceptance criteria, the account-deletion wording, the access contract and the component documents before any space code
**Complexity**: 3 points
**Dependencies**: all 66 v1.0 and v1.1 tasks open on 2026-12-03 (the `depends_on` list above; AZ-3911 left it when it was parked, D39; AZ-3799, AZ-3836, AZ-3932, AZ-3951, AZ-3952, AZ-3972, AZ-3983, AZ-3984 likewise, D47)
**Component**: 01 identity (documents)
**Tracker**: AZ-4474
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n01

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`

## Problem

Shared folders are outside every current acceptance criterion and component document, and AC-27 reads as if everything a person uploaded must go when their account goes.

## Outcome

- The project acceptance criteria name the space behaviour, each with a release tag chosen with the owner.
- AC-27 says: deleting a person's account removes their own tree; files committed into a space belong to the space and stay until the space is deleted.
- The access contract is frozen and the component documents of 01, 02, 03, 05, 06, 07, 07a, 08, 11, 12, 13, 14, 15, 16 and 20 say what changes.

## Scope

### Included
- Acceptance criteria for the six checks of the design, section 9
- AC-27 wording
- Contract and component documents
- Restrictions: release list
- Re-check of the design's line references and sizes against the code as it is then

### Excluded
- Any code
- A server-side move from a personal tree into a space (not planned)
- Rights per subfolder, user groups, members managing spaces

## Acceptance Criteria

**AC-1: Criteria exist**
Given the design's section 9 checks
When the acceptance criteria are updated
Then each check has one criterion and the traceability documents name it

**AC-2: Account deletion wording**
Given AC-27
When it is reworded
Then it separates a person's own tree from space content, and ADR-018 is cited

**AC-3: Contract frozen**
Given the draft `_docs/02_document/contracts/01_identity/spaces.md`
When it is reviewed against the code
Then its status is frozen and every consuming task still matches it

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Document review: Criteria exist | Each check has one criterion and the traceability documents name it |
| AC-2 | Document review: Account deletion wording | It separates a person's own tree from space content, and ADR-018 is cited |
| AC-3 | Document review: Contract frozen | Its status is frozen and every consuming task still matches it |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- ADR-018 is the model; changing it needs a new ADR.

## Risks & Mitigation

**Risk 1: Stale design**
- *Risk*: the code moved while v1.0 and v1.1 were built
- *Mitigation*: re-check every cited line and size first and say what changed

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Release number of team spaces and its order against v1.2 (vault) are not fixed | Owner | open | Medium |
