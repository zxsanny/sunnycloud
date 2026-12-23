---
order: 815
origin: operator
depends_on: [AZ-4477, AZ-4479, AZ-4481, AZ-4483, AZ-4484, AZ-4486, AZ-4487]
---
# Team spaces: HTTP API for spaces and their administration

**Task**: AZ-4488_http_space_routes
**Name**: Space HTTP API
**Description**: Space routes mirror the tree, transfer, feed and link operations under a space, plus list-my-spaces and administration, all in the OpenAPI document
**Complexity**: 5 points
**Dependencies**: AZ-4477_identity_space_gate, AZ-4479_tree_space_writes, AZ-4481_transfer_space_caps, AZ-4483_feed_space_hold_cap, AZ-4484_sharing_space_links, AZ-4486_admin_space_lifecycle, AZ-4487_space_quota_admin
**Component**: 11 http_api
**Tracker**: AZ-4488
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n15

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

No route can address another tree than the caller's own.

## Outcome

- Members use the same operations on a space through separate routes.
- An older server answers not found for a space route, so a client never writes into the wrong tree.
- Admins manage spaces and members over the API.

## Scope

### Included
- Space routes and their authorization
- List of my spaces with role
- Admin routes
- OpenAPI entries

### Excluded
- Live updates (realtime task)

## Acceptance Criteria

**AC-1: Gate on every route**
Given each space route
When a non-member calls it
Then not found

**AC-2: Reader**
Given each writing route
When a reader calls it
Then forbidden

**AC-3: Documented**
Given the route registry
When the OpenAPI document is generated
Then every space route is in it and the parity checks pass

**AC-4: Device tokens**
Given a desktop device token
When that actor calls sync operations on a space it belongs to
Then they work, and administration is refused

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Gate on every route | Not found |
| AC-2 | Reader | Forbidden |
| AC-3 | Documented | Every space route is in it and the parity checks pass |
| AC-4 | Device tokens | They work, and administration is refused |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- APIs live under `/api/v1`.

## Risks & Mitigation

**Risk 1: A route bypasses the gate**
- *Risk*: a handler registered without it
- *Mitigation*: the registry refuses a space route without a space scope

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |

## Contract

This task implements or consumes the contract at `_docs/02_document/contracts/01_identity/spaces.md`.
Consumers read that file, not this task spec.
