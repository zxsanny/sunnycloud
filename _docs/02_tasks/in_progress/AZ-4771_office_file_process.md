# Separate process for Excel and Word files, with a save check

**Task**: AZ-4771_office_file_process
**Name**: Separate process for Excel and Word files, with a save check
**Complexity**: 5 points
**Dependencies**: AZ-4767
**Component**: 22 live_edit, 10 decoder
**Tracker**: AZ-4771
**Epic**: AZ-4763

## Problem
Office files come from outside and their parsers are large. Today the server never parses one.

## Acceptance Criteria
**AC-1**: The parser runs in a process of its own without network and without credentials (ADR-009); a crash, a hang or too much memory ends that file's room only, with a message to the people in it.
**AC-2**: Before a save is accepted, every part of the original file that nobody touched is in the new one. A save that would lose a part is refused, the last good revision stays, and the people are told.
**AC-3**: The room keeps its journal and rights rules of the text files; the process holds no state that a restart needs.

## Constraints
One engine at a time: this task carries the Excel engine (BetterOffice, D13) far enough to open and save a file unchanged. Limits for file size and unpacked size are part of the task.
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Vault files, old formats (`.xls`, `.doc`), the phone and desktop apps.
