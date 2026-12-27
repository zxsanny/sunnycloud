---
loop: 46
branch: loop/46-zip-dragdrop-mts
---
# Move files and folders by drag and drop

**Task**: AZ-4932_drag_and_drop
**Name**: Move files and folders by drag and drop
**Description**: Dragging selected files and folders onto a folder moves them there; files from the computer can be dropped on a folder too.
**Complexity**: 3 points
**Dependencies**: AZ-4701
**Component**: 16 web_app
**Tracker**: AZ-4932
**Epic**: none

## Problem
Files could be moved only through the "Move to…" dialog, and files from the computer only dropped into the open folder (owner, 2026-12-27: "Make possible to drag and drop files and folders").

## Acceptance Criteria
**AC-1**: A row or tile dragged onto a folder, in the list, in the grid or in the path above, moves there. A selected one takes the whole selection.
**AC-2**: The folder under the pointer is marked. A folder cannot be dropped on itself, and a drop where the item already is does nothing.
**AC-3**: When other people would get access by the move, or that cannot be checked, the move dialog opens at that folder and asks first.
**AC-4**: A refused item stays, with the reason on its row.
**AC-5**: Files and folders from the computer dropped on a folder go into that folder; elsewhere on the page into the open one.
**AC-6**: Nothing goes into a vault by a drop: its files must be encrypted first. The page says so.
**AC-7**: Where the person may only view, nothing can be dragged.

## Decisions
The drop uses the same move as the dialog, with the same question about access, so there is one way a file moves.

## Flagged concerns
None.

## Out of scope
Dragging on the vault page, dragging a file out to the desktop, undo, touch screens.
