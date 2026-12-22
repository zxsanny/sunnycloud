---
order: 808
origin: operator
depends_on: [AZ-4480]
---
# Team spaces: upload caps per person, space quota, removal ends uploads

**Task**: AZ-4481_transfer_space_caps
**Name**: Upload caps in a space
**Description**: Open-session and in-flight caps count per person, bytes count against the tree, and a removed writer's uploads stop
**Complexity**: 2 points
**Dependencies**: AZ-4480_transfer_space_keys
**Component**: 03 transfer
**Tracker**: AZ-4481
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n08

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Caps are per account, so one member could use up the whole space's upload slots.

## Outcome

- One member at their cap does not stop another.
- Reservations and usage count against the space's quota.
- After removal no block or commit of that person is accepted.

## Scope

### Included
- Caps by actor
- Reservation against the tree
- Refusal after removal

### Excluded
- Admin limits (quota task)

## Acceptance Criteria

**AC-1: Independent caps**
Given a writer at the session cap
When another writer starts an upload
Then it starts

**AC-2: Space limit**
Given several writers uploading concurrently
When their sum would pass the space limit
Then the excess is refused and usage never exceeds the limit

**AC-3: Removed uploader**
Given a removed writer with an open session
When that actor sends a block or commits after 5 s
Then it is refused and the reservation is released at expiry

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Independent caps | It starts |
| AC-2 | Space limit | The excess is refused and usage never exceeds the limit |
| AC-3 | Removed uploader | It is refused and the reservation is released at expiry |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- A person's total in-flight load across trees stays bounded.

## Risks & Mitigation

**Risk 1: Caps multiplied by spaces**
- *Risk*: per-tree caps let one person open many more uploads
- *Mitigation*: a total per person applies

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
