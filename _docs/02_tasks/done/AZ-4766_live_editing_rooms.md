---
loop: 23
branch: loop/23-office-editors
---
# Live editing: WebSocket route and rooms

**Task**: AZ-4766_live_editing_rooms
**Name**: Live editing: WebSocket route and rooms
**Complexity**: 5 points
**Dependencies**: AZ-4765
**Component**: 11 http_api
**Tracker**: AZ-4766
**Epic**: AZ-4763

## Problem
The server has no place where several people meet in one file.

## Acceptance Criteria
**AC-1**: Given two signed-in people who may edit a file, when both open it, then both are in one room and each sees the other's name.
**AC-2**: A person who may only view gets every change and every edit they send is refused.
**AC-3**: Given a share is removed or lowered, when the person is in the room, then their right changes at once, without a new connection.
**AC-4**: A wrong origin, a missing session, a file of a vault, too many people, rooms or bytes are refused with the code of the contract.
**AC-5**: The existing realtime channel keeps its limits.

## Constraints
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Saving, file formats.
