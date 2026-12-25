---
loop: 42
branch: dev
---
# Administrators read the activity log over the API

**Task**: AZ-4845_activity_log_read
**Complexity**: 5 points
**Dependencies**: AZ-4844
**Component**: shared audit, contracts, 01 identity, 07 admin, 11 http_api
**Tracker**: AZ-4845
**Epic**: AZ-3624

## Acceptance Criteria

- **AC-1**: `GET /api/v1/admin/activity` answers an admin session; anybody else gets 403 before anything is read.
- **AC-2**: Each entry has its time, event, action, and the people and teams in it with their names read now. An account that is gone has `name: null`. No file name, node id or public link token is in the answer. An address is there only when a limit was hit.
- **AC-3**: Newest first, at most 100 a page, continued with `before`: no entry twice, none missed while new ones arrive.
- **AC-4**: Filters: `person` (as actor or as the person concerned), `kind` (security, sharing, admin, server), `from`, `to`. A wrong value is a 400.
- **AC-5**: Routine check summaries and vault failures are not in the answer.
- **AC-6**: `GET /api/v1/accounts/me` says for how many days activity is kept (`null`: for ever).

Decisions D86, D87, D88: `_docs/02_task_plans/admin-panel-and-activity-log/decisions.md`. Scenarios: `_docs/02_task_plans/admin-panel-and-activity-log/scenarios.md`.
