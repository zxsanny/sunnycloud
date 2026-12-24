---
loop: 34
branch: dev
---
# Earlier versions of a file in the tree: list, read, restore

**Task**: AZ-4792_version_history_tree
**Name**: Earlier versions of a file in the tree: list, read, restore
**Complexity**: 5 points
**Dependencies**: AZ-3715, AZ-4698
**Component**: 02 tree
**Tracker**: AZ-4792
**Epic**: AZ-4790

## Design
Earlier version, listing, restoring and quota as in ADR-026 and `contracts/02_tree/tree_service.md`, "Earlier versions". Decisions: `_docs/02_task_plans/file-version-history/decisions.md` (D74 to D76).

## Acceptance Criteria
| id | Given | Then |
|----|-------|------|
| AC-1 | A file was replaced twice | the current and the earlier versions are listed, newest first, with author, size and the day they are kept until; pages do not overlap |
| AC-2 | An earlier version is restored | its content is current, the replaced one is an earlier version for the full time, and the feed carries one change |
| AC-3 | The restore does not fit the quota | it is refused and nothing changes; only the growth counts |
| AC-4 | The content was collected, or the revision is of another file | it is refused and nothing changes |
| AC-5 | A member who may only view, or whose share ended | refused, also inside the transaction |

## Not here
Removing one version for good; a longer time for some files.
