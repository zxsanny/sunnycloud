---
loop: 14
branch: dev
---
# HTTP routes with a sign-in class of their own

**Task**: AZ-4742_storage_machine_routes
**Name**: HTTP routes with a sign-in class of their own
**Description**: Storage machines of family members (step 4 of `team-pool/design.md`): hTTP routes with a sign-in class of their own.
**Complexity**: 3 points
**Dependencies**: AZ-4739, AZ-4740, AZ-4741
**Component**: 11 http_api
**Tracker**: AZ-4742
**Epic**: AZ-4473

## Problem
Family members cannot lend disk space: the only machine kind that keeps copies holds the master key.

## Acceptance Criteria
Scenarios S3 of `_docs/02_task_plans/storage-machines-of-members/feature-description.md`.

**AC-1**: A storage machine token opens only the storage machine routes; every other credential is refused there, and its token everywhere else.
**AC-2**: The join route answers every refusal alike and counts it, before any work for an oversized body.
**AC-3**: Routes for a person's own machines (add, list, remove) and for the admin (list, remove, allow a person to lend).
**AC-4**: OpenAPI, the generated cross-account matrix and the web client types cover the new routes.

Every criterion has a test of our own logic; real machines are checked once by hand and recorded.

## Scope
### Excluded
Web pages (AZ-4745).

## Constraints
- `_docs/02_task_plans/storage-machines-of-members/decisions.md` D1 to D4 (owner, 2026-12-22); ports only between components (ADR-015).
- No key, account name, file name or database row reaches a lending computer. Every time that decides something is the main server's.

## Flagged concerns
| Concern | Policy / owner | Status | Severity |
|---|---|---|---|
| revisit-security: encrypted files of other people on a member's computer, public join route, a new token kind | security audit of this loop | open | High |
