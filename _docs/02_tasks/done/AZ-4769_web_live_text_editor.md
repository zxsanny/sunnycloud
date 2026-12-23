---
loop: 23
branch: loop/23-office-editors
---
# Text editor in the browser: live changes, cursors, line numbers, search

**Task**: AZ-4769_web_live_text_editor
**Name**: Text editor in the browser: live changes, cursors, line numbers, search
**Complexity**: 5 points
**Dependencies**: AZ-4768
**Component**: 16 web_app
**Tracker**: AZ-4769
**Epic**: AZ-4763

## Problem
Text opens in a plain text box for one person.

## Acceptance Criteria
**AC-1**: Typing shows at once and does not wait for the network.
**AC-2**: Other people's changes and named cursors appear without a reload.
**AC-3**: Given the connection is lost, when it returns, then edits made meanwhile are merged; until then the dialog says it is offline.
**AC-4**: Undo reverts only the person's own edits.
**AC-5**: Line numbers and search work, and the page has no violation of `deploy/compose/csp.txt`.
**AC-6**: Closing with edits the server has not confirmed asks first.

## Constraints
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Highlighting (AZ-4770), vault files.
