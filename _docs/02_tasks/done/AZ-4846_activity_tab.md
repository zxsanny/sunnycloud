---
loop: 42
branch: dev
---
# Activity tab on the admin page, and a note for everyone about what admins see

**Task**: AZ-4846_activity_tab
**Complexity**: 5 points
**Dependencies**: AZ-4845
**Component**: 16 web_app
**Tracker**: AZ-4846
**Epic**: AZ-3624

## Acceptance Criteria

- **AC-1**: The tab shows time and one plain sentence per entry, grouped by nothing, newest first, with "Show more".
- **AC-2**: Filters for person, kind and date; an empty result says so.
- **AC-3**: An unknown event or action reads as a general sentence. A missing actor reads by event: a visitor, the server or its operator.
- **AC-4**: The Account page says what administrators can see, what they cannot, and for how long.

Decisions D86, D87, D88: `_docs/02_task_plans/admin-panel-and-activity-log/decisions.md`. Scenarios: `_docs/02_task_plans/admin-panel-and-activity-log/scenarios.md`.
