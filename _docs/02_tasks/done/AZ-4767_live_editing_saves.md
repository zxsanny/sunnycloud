---
loop: 23
branch: loop/23-office-editors
---
# Live editing: the server saves the open file and survives a crash

**Task**: AZ-4767_live_editing_saves
**Name**: Live editing: the server saves the open file and survives a crash
**Complexity**: 5 points
**Dependencies**: AZ-4766
**Component**: 11 http_api
**Tracker**: AZ-4767
**Epic**: AZ-4763

## Problem
With several people in one file nobody's browser can be the one that saves.

## Acceptance Criteria
**AC-1**: Save, a quiet period and the last person leaving each store at most one new revision, and none when nothing changed.
**AC-2**: Given the file changed outside the room, when the room saves, then today's conflict-copy rule applies and everyone in the room is told.
**AC-3**: Given the server stops hard, when it starts again, then every edit it had confirmed is there.
**AC-4**: The journal on disk is encrypted and is removed after the save it covers.
**AC-5**: A save that fails is shown to everyone, the edits stay, and it is tried again.

## Constraints
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Version history.
