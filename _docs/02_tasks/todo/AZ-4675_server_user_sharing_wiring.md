---
order: 850
origin: operator
depends_on: [AZ-4673, AZ-4674]
---
# Sharing with users: server wiring of sharing with users

**Task**: AZ-4675_server_user_sharing_wiring
**Name**: Server wiring of sharing with users
**Complexity**: 2 points
**Dependencies**: AZ-4673_http_shared_uploads, AZ-4674_realtime_shared_folder
**Component**: 12 server
**Tracker**: AZ-4675
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

The parts are not connected in `serve`.

## Outcome

- The services, the guard and the erase hook are wired; the doctor and the schema checks know the table.

Excluded: Web.

## Acceptance Criteria

**AC-1: Wired**
Given a running server
When one user shares a folder with another
Then the member opens it and saves a file in it

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
