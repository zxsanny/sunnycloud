# Contract: space access

**Component**: 01 identity
**Producer task**: AZ-4477 — AZ-4477_identity_space_gate
**Consumer tasks**: AZ-4478, AZ-4479, AZ-4481, AZ-4482, AZ-4484, AZ-4485, AZ-4488, AZ-4489, AZ-4496
**Version**: 0.1.0
**Status**: draft (frozen by AZ-4474)
**Last Updated**: 2026-12-03

## Purpose

How a signed-in person gets access to a space (ADR-018). Row-level security separates trees but knows no members,
so every component reaches a space through this gate only.

## Shape

| Name | Input | Result | Errors |
|------|-------|--------|--------|
| open scope | person, space id, wanted access (read or write) | space scope: tree, actor, role | not found (unknown space or not a member), forbidden (reader asks to write), account not active |
| recheck in transaction | open transaction, space scope | role locked for the transaction | the same |
| revalidate | space scope | still valid, or lost | — |
| my spaces | person | spaces with name and role | account not active |

## Invariants

- A space scope can only be produced by the gate.
- A non-member and an unknown id get the same answer.
- Removal or demotion takes effect for new calls at once and for held reads, streams and uploads within 5 s.
- A write rechecks the role inside its own transaction.
- The tree owns files, quota and feed; the actor is recorded as author.
- A space has no identity, session or device token.

## Roles

`reader`: list, read, download, follow changes. `writer`: reader plus every change and public links.
Administration of spaces and members belongs to installation admins.
