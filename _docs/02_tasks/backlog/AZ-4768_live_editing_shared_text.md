---
loop: 23
branch: loop/23-office-editors
---
# Live editing: shared text on the server

**Task**: AZ-4768_live_editing_shared_text
**Name**: Live editing: shared text on the server
**Complexity**: 3 points
**Dependencies**: AZ-4766, AZ-4767
**Component**: 11 http_api
**Tracker**: AZ-4768
**Epic**: AZ-4763

## Problem
Text rooms need one shared text that merges edits.

## Acceptance Criteria
**AC-1**: Edits by two people at the same place are both in the text, and everyone ends with the same text.
**AC-2**: The saved file has the line endings and the byte order mark it had when it was opened.
**AC-3**: A file that is not UTF-8 text or is above the limit is refused, and nothing is written.

## Constraints
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Highlighting, interface.
