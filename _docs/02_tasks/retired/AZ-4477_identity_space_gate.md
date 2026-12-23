---
order: 805
origin: operator
depends_on: [AZ-4476, AZ-4478]
---
# Team spaces: the one membership gate to a space

**Task**: AZ-4477_identity_space_gate
**Name**: Space access gate
**Description**: One function turns a signed-in person and a space id into a space scope with a role, and nothing else can obtain that scope
**Complexity**: 3 points
**Dependencies**: AZ-4476_identity_space_membership, AZ-4478_space_actor_ports
**Component**: 01 identity
**Tracker**: AZ-4477
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n04

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Row-level security separates trees but knows nothing about members, so one missed check would expose a whole space.

## Outcome

- A space scope can only be obtained from the gate.
- A non-member gets the same answer as for a missing space.
- A reader cannot obtain a write scope.

## Scope

### Included
- The gate and its role check
- Recheck of membership inside a write transaction
- Revalidation for long-held reads

### Excluded
- HTTP routing
- Rights per subfolder

## Acceptance Criteria

**AC-1: Non-member**
Given a person outside the space
When that actor asks for any scope
Then the answer equals the answer for an unknown id

**AC-2: Reader**
Given a reader
When that actor asks for a write scope
Then it is refused as forbidden

**AC-3: Removal racing a write**
Given a writer is removed while their write transaction starts
When both commit in some order
Then the write either happens before the removal or is refused, never after it

**AC-4: Disabled person**
Given a disabled or deleting person who is still a member
When that actor asks for a scope
Then it is refused

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Non-member | The answer equals the answer for an unknown id |
| AC-2 | Reader | It is refused as forbidden |
| AC-3 | Removal racing a write | The write either happens before the removal or is refused, never after it |
| AC-4 | Disabled person | It is refused |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Behaviour is fixed by `_docs/02_document/contracts/01_identity/spaces.md`.

## Risks & Mitigation

**Risk 1: A second way to a space scope appears**
- *Risk*: a later service builds the scope itself
- *Mitigation*: the scope type cannot be constructed outside the gate

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: this gate is the only barrier between users and a space (ADR-018) | Security audit | open | High |

## Contract

This task implements or consumes the contract at `_docs/02_document/contracts/01_identity/spaces.md`.
Consumers read that file, not this task spec.
