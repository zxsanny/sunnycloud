---
loop: 34
branch: dev
---
# Versions of shared and team files for people who may edit

**Task**: AZ-4795_version_history_shared
**Name**: Versions of shared and team files for people who may edit
**Complexity**: 5 points
**Dependencies**: AZ-4793, AZ-4794
**Component**: 06 sharing, 11 http_api, 16 web_app
**Tracker**: AZ-4795
**Epic**: AZ-4790

## Design
Owner decision D75: the owner and people who may edit. Decisions: `_docs/02_task_plans/file-version-history/decisions.md` (D74 to D76).

## Acceptance Criteria
| id | Given | Then |
|----|-------|------|
| AC-1 | A person who may edit | sees and restores versions, also from before the invitation; the owner sees who saved each version |
| AC-2 | A person who may only view | is not offered it, and the server refuses (403) |

## Not here
A separate right for versions.
