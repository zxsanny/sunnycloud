# Shared Excel file on the server

**Task**: AZ-4772_shared_excel_on_the_server
**Name**: Shared Excel file on the server
**Complexity**: 5 points
**Dependencies**: AZ-4764, AZ-4771
**Component**: 22 live_edit
**Tracker**: AZ-4772
**Epic**: AZ-4763

## Problem
BetterOffice's own sharing refuses row, column and sheet changes, so the order of edits is ours (D13).

## Acceptance Criteria
**AC-1**: Two people edit cells, rows, columns and sheets at once and end with the same workbook as the server.
**AC-2**: A value typed while somebody else inserts a row above lands in the row its author saw.
**AC-3**: Undo reverts only the person's own last edit, or says why it cannot.
**AC-4**: An edit after which the engine would refuse the save (a table heading that no longer matches, `1-Book1.xlsx`) is refused before it is confirmed.

## Constraints
Findings of the proof in `decisions.md` (Result of the proof) apply: an edit with `"applied": false` leaves no undo step; restore the stored cell instead of retyping it. Still to be proved here: undo of row, column and sheet edits, and removing a sheet.
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Vault files, old formats (`.xls`, `.doc`), the phone and desktop apps.
