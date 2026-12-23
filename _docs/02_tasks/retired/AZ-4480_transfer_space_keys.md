---
order: 807
origin: operator
depends_on: [AZ-4478]
---
# Team spaces: upload keys of two members never collide

**Task**: AZ-4480_transfer_space_keys
**Name**: Upload keys per person
**Description**: Client keys, staged keys and commit ids are namespaced by the acting person
**Complexity**: 2 points
**Dependencies**: AZ-4478_space_actor_ports
**Component**: 03 transfer
**Tracker**: AZ-4480
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n07

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Upload keys are unique per account, so two members uploading a file of the same name and size into one folder would share one session.

## Outcome

- Two people always get separate sessions, staged blobs and commit receipts.
- A person's resume and idempotency work as before.

## Scope

### Included
- Key namespacing for sessions, staged files and receipts

### Excluded
- Caps (caps task)

## Acceptance Criteria

**AC-1: No shared session**
Given two writers with the same client key
When both start uploads
Then each gets its own session and the stored files never mix

**AC-2: Own commit id**
Given two writers sending the same commit id
When both commit
Then each gets its own result

**AC-3: Resume**
Given one writer
When that actor restarts an upload
Then the same session resumes

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | No shared session | Each gets its own session and the stored files never mix |
| AC-2 | Own commit id | Each gets its own result |
| AC-3 | Resume | The same session resumes |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Sessions in flight during the upgrade must still resume.

## Risks & Mitigation

**Risk 1: Hijack of another member's session**
- *Risk*: a guessed session id
- *Mitigation*: a session answers only its own actor

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
