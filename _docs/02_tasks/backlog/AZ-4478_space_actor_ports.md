---
order: 804
origin: operator
depends_on: [AZ-4475]
---
# Team spaces: ports carry the acting person and the owning tree

**Task**: AZ-4478_space_actor_ports
**Name**: Actor and tree in ports
**Description**: Ports that today take one account take the acting person and the owning tree, with personal use unchanged
**Complexity**: 3 points
**Dependencies**: AZ-4475_identity_space_accounts
**Component**: contracts
**Tracker**: AZ-4478
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n05

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

The commit actor and the account guard know one account, which cannot express a person writing into a space.

## Outcome

- Every port that writes or authorizes names both the person and the tree; for personal files they are the same.
- All implementers and test doubles compile and behave as before.

## Scope

### Included
- Shared port types and their implementers
- Error variants for forbidden and lost access

### Excluded
- Role checks (gate task)
- Space behaviour in components

## Acceptance Criteria

**AC-1: Personal unchanged**
Given the existing component tests
When they run after the change
Then they pass without behaviour changes

**AC-2: Both named**
Given a write for a space
When it passes a port
Then the person and the tree are both available to the receiver

**AC-3: Exhaustive consumers**
Given a new error variant
When the workspace builds
Then every consumer handles it explicitly

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Personal unchanged | They pass without behaviour changes |
| AC-2 | Both named | The person and the tree are both available to the receiver |
| AC-3 | Exhaustive consumers | Every consumer handles it explicitly |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Ports-only dependencies between components (ADR-015).

## Risks & Mitigation

**Risk 1: Silent default**
- *Risk*: an implementer treats person and tree as equal
- *Mitigation*: no constructor derives one from the other except the personal one

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |

## Contract

This task implements or consumes the contract at `_docs/02_document/contracts/01_identity/spaces.md`.
Consumers read that file, not this task spec.
