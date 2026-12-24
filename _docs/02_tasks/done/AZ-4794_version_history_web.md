---
loop: 34
branch: dev
---
# The version history of a file in the web app

**Task**: AZ-4794_version_history_web
**Name**: The version history of a file in the web app
**Complexity**: 3 points
**Dependencies**: AZ-4793
**Component**: 16 web_app
**Tracker**: AZ-4794
**Epic**: AZ-4790

## Design
"Version history…" in the row menu and the right-click menu opens a dialog (`pages/files/VersionsDialog.svelte`). Decisions: `_docs/02_task_plans/file-version-history/decisions.md` (D74 to D76).

## Acceptance Criteria
| id | Given | Then |
|----|-------|------|
| AC-1 | A file with earlier versions | each is shown with time, author, size and the day it is kept until, with Download and Restore |
| AC-2 | Saves of one person within ten minutes | are one row that opens |
| AC-3 | A restore | updates the list and the folder; a refusal says why in plain words |

## Not here
A preview of an earlier version; a comparison of two.
