---
loop: 42
branch: dev
---
# The activity log records invites and the operator's commands

**Task**: AZ-4844_activity_log_missing_events
**Complexity**: 3 points
**Dependencies**: AZ-3817
**Component**: 01 identity, 12 operator_cli
**Tracker**: AZ-4844
**Epic**: AZ-3624

## Acceptance Criteria

- **AC-1**: Creating and revoking an invite writes one `admin_action` with the admin and the invite id, in the same transaction. A refused revoke writes nothing. An admin invite made by the operator has no actor.
- **AC-2**: `admin epoch-bump`, `admin restore` (not a dry run), `admin rewrap`, `admin import` and `admin media-requeue` write one `admin_action` without an actor once they changed something, with the account when there is one.
- **AC-3**: Ids and codes only: no invite note, token, path or name.

Decisions D86, D87, D88: `_docs/02_task_plans/admin-panel-and-activity-log/decisions.md`. Scenarios: `_docs/02_task_plans/admin-panel-and-activity-log/scenarios.md`.
