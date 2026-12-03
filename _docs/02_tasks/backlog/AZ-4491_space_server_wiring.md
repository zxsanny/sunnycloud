---
order: 818
origin: operator
depends_on: [AZ-4485, AZ-4488, AZ-4489, AZ-4490]
---
# Team spaces: the shipped server runs spaces end to end

**Task**: AZ-4491_space_server_wiring
**Name**: Space server wiring
**Description**: The server binary wires the real gate, hooks and routes so that spaces work in the shipped product
**Complexity**: 3 points
**Dependencies**: AZ-4485_media_vault_in_spaces, AZ-4488_http_space_routes, AZ-4489_http_space_realtime, AZ-4490_cli_space_commands
**Component**: server (composition root)
**Tracker**: AZ-4491
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n18

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Components built against test doubles do nothing until the server wires the real ones.

## Outcome

- Every space port has its production implementation wired.
- An admin can create a space, a writer uploads, a reader sees the file and cannot change it.

## Scope

### Included
- Composition of the space services and lifecycle hooks
- Start-up checks

### Excluded
- New infrastructure tests (owner 2026-12-02)

## Acceptance Criteria

**AC-1: Wired**
Given the shipped server
When it starts
Then no space port is served by a double or a stub

**AC-2: Flow**
Given an admin and two members
When create, upload, read, remove
Then each step behaves as the criteria say

**AC-3: Hooks**
Given a person's account deletion on the shipped server
When it finishes
Then membership and link hooks have run

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Wired | No space port is served by a double or a stub |
| AC-2 | Flow | Each step behaves as the criteria say |
| AC-3 | Hooks | Membership and link hooks have run |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- The pipeline itself must be real; a scaffold does not count.

## Risks & Mitigation

**Risk 1: Missing hook registration**
- *Risk*: a component not added to the list
- *Mitigation*: a wiring check by behaviour

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
