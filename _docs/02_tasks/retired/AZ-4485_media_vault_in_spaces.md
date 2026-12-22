---
order: 812
origin: operator
depends_on: [AZ-4479]
---
# Team spaces: previews for space files, no vault in a space

**Task**: AZ-4485_media_vault_in_spaces
**Name**: Media and vault in spaces
**Description**: Space files get thumbnails and transcodes with fair scheduling, and a vault cannot be created in or moved into a space
**Complexity**: 3 points
**Dependencies**: AZ-4479_tree_space_writes
**Component**: 08 media_jobs, 20 vault_service
**Tracker**: AZ-4485
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n12

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Media jobs and vault rules assume a person's tree.

## Outcome

- Space uploads get the same previews.
- Job fairness treats a space like an account, so a busy space does not starve people.
- Vault creation in a space is refused.

## Scope

### Included
- Job planning and fairness for spaces
- Vault refusal

### Excluded
- Shared vaults

## Acceptance Criteria

**AC-1: Previews**
Given a photo committed into a space
When jobs run
Then its thumbnail is available to members only

**AC-2: Fairness**
Given a space with a large backlog
When a person uploads one photo
Then the person's job is not queued behind the whole backlog

**AC-3: No vault**
Given a writer or admin
When that actor creates a vault in a space
Then it is refused

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Previews | Its thumbnail is available to members only |
| AC-2 | Fairness | The person's job is not queued behind the whole backlog |
| AC-3 | No vault | It is refused |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- A vault has a single owner (ADR-007).

## Risks & Mitigation

**Risk 1: Derived files visible outside**
- *Risk*: a preview lookup misses the gate
- *Mitigation*: previews are reached only through the space scope

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
