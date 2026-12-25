---
loop: 42
branch: dev
---
# An administrator deletes another person's account in the web app

**Task**: AZ-4847_admin_deletes_a_person
**Complexity**: 3 points
**Dependencies**: AZ-3819, AZ-3820
**Component**: contracts, 07 admin, 11 http_api, 16 web_app
**Tracker**: AZ-4847
**Epic**: AZ-3624

## Acceptance Criteria

- **AC-1**: `DELETE /api/v1/admin/users/{id}` starts the same deletion as the operator's command: signed out at once, files erased within the deadline; the log names the admin.
- **AC-2**: Not an admin session: 403. Unknown account: 404. Nothing changes.
- **AC-3**: The last active admin: 409 `last_admin`, nothing changes.
- **AC-4**: The web page asks for the person's name (their id when they have none) before the button works, and offers no delete on the admin's own row.

Closes G-AS-1.

Decisions D86, D87, D88: `_docs/02_task_plans/admin-panel-and-activity-log/decisions.md`. Scenarios: `_docs/02_task_plans/admin-panel-and-activity-log/scenarios.md`.
