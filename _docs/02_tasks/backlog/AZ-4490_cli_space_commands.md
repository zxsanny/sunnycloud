---
order: 817
origin: operator
depends_on: [AZ-4486, AZ-4487]
---
# Team spaces: operator commands for spaces and memberships after a restore

**Task**: AZ-4490_cli_space_commands
**Name**: Space operator commands
**Description**: The operator lists spaces and members, restores a file in a space, and is told to review memberships after a database restore
**Complexity**: 2 points
**Dependencies**: AZ-4486_admin_space_lifecycle, AZ-4487_space_quota_admin
**Component**: 12 operator_cli
**Tracker**: AZ-4490
**Epic**: AZ-4473 (E-32)
**Ref**: E-32/n17

## Dependencies

### Document Dependencies
- `_docs/02_task_plans/team-folders/design.md` and `_docs/02_document/adr/018_team-spaces-as-accounts.md`
- `_docs/02_document/contracts/01_identity/spaces.md`

## Problem

Operator tools address people's accounts only, and an old backup brings removed members back.

## Outcome

- Spaces and their members can be listed.
- File restore accepts a space.
- The restore runbook has a membership review step with a command that prints them.

## Scope

### Included
- List commands
- Restore for a space file
- Runbook text

### Excluded
- Automatic reconciliation of memberships after a restore
- New doctor HTTP checks

## Acceptance Criteria

**AC-1: List**
Given spaces with members
When the operator lists them
Then ids, names, members and roles are shown

**AC-2: Restore**
Given a deleted space file within retention
When the operator restores it
Then members see it again

**AC-3: After restore**
Given a database restored from an older backup
When the operator follows the runbook
Then the membership review is a named step

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | List | Ids, names, members and roles are shown |
| AC-2 | Restore | Members see it again |
| AC-3 | After restore | The membership review is a named step |

## Blackbox Tests

None new: tests cover the product's own logic at component level (owner, 2026-12-02).

## Constraints

- Commands run in system scope.

## Risks & Mitigation

**Risk 1: Removed member regains access**
- *Risk*: restore from an older backup
- *Mitigation*: the runbook review; stated in the product text

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: a restore restores older memberships | Operator | open | Medium |
