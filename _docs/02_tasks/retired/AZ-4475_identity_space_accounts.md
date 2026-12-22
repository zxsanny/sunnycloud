---
order: 802
origin: operator
depends_on: [AZ-4474]
---
# Team spaces: space accounts and membership storage that can never sign in

**Task**: AZ-4475_identity_space_accounts
**Name**: Space accounts
**Description**: Store a space as an account of its own kind with members, and make it impossible for anyone to sign in as it
**Complexity**: 5 points
**Dependencies**: AZ-4474_space_contracts_acceptance
**Component**: 01 identity
**Tracker**: AZ-4475
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n02

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Every tree belongs to an account that a person signs in to; a shared tree needs an owner that nobody can become.

## Outcome

- A space is an account of kind space with no identity, session or device token.
- Memberships are stored with a role of reader or writer, visible only to that member and that space.
- Existing accounts are people and behave as before.

## Scope

### Included
- Schema change, reversible
- Row-level security policy for memberships
- Refusal of identities, sessions and recovery invites for a space
- Admin account list shows people only

### Excluded
- Creating and managing spaces (membership task)
- The access gate

## Acceptance Criteria

**AC-1: No identity**
Given a space
When any path tries to give it an identity or session
Then it is refused, by the service and by the database

**AC-2: No takeover by recovery**
Given a space id
When an operator or admin asks for a recovery invite for it
Then no invite is created

**AC-3: People unchanged**
Given existing accounts and admins
When the schema change runs forward and back
Then no account changes and the last-admin rule counts people only

**AC-4: Membership visibility**
Given two members and a stranger
When each reads memberships
Then the stranger sees none

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | No identity | It is refused, by the service and by the database |
| AC-2 | No takeover by recovery | No invite is created |
| AC-3 | People unchanged | No account changes and the last-admin rule counts people only |
| AC-4 | Membership visibility | The stranger sees none |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- A space never has the admin role.
- Migrations are reversible and run by the migrator role (ADR-014).

## Risks & Mitigation

**Risk 1: Space becomes sign-in-able**
- *Risk*: a forgotten path attaches an identity
- *Mitigation*: database constraint besides the service check

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: memberships are a new table under row-level security | Security audit | open | High |
