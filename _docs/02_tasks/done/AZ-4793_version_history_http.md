---
loop: 34
branch: dev
---
# Versions over HTTP: list, download, restore, and the guard for open files

**Task**: AZ-4793_version_history_http
**Name**: Versions over HTTP: list, download, restore, and the guard for open files
**Complexity**: 5 points
**Dependencies**: AZ-4792
**Component**: 11 http_api, 22 live_edit
**Tracker**: AZ-4793
**Epic**: AZ-4790

## Design
Three routes, for own files and below `/received-shares/{share_id}` (`contracts/11_http_api/api_v1_surface.md`). `LiveEditing::in_use` tells whether a file is open. Decisions: `_docs/02_task_plans/file-version-history/decisions.md` (D74 to D76).

## Acceptance Criteria
| id | Given | Then |
|----|-------|------|
| AC-1 | The owner | lists, downloads and restores a version |
| AC-2 | Another account, or no session | gets 404 or 401, as on every file route |
| AC-3 | Somebody has the file open for editing | 409 `file_in_use`, nothing changes; it works once the file is closed |

## Not here
The phone and desktop apps.
