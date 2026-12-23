# Excel editing: cells, selection, formula line, toolbar, keyboard

**Task**: AZ-4774_web_excel_editing
**Name**: Excel editing: cells, selection, formula line, toolbar, keyboard
**Complexity**: 5 points
**Dependencies**: AZ-4773
**Component**: 16 web_app
**Tracker**: AZ-4774
**Epic**: AZ-4763

## Problem
The grid only shows.

## Acceptance Criteria
**AC-1**: Typing, deleting, copying and pasting cells work with the keyboard and show at once.
**AC-2**: The formula line shows and edits the formula of the selected cell.
**AC-3**: The toolbar has bold, italic, colours, number format, and rows, columns and sheets in and out.
**AC-4**: The selections of other people are shown with their names.
**AC-5**: When a workbook refuses row or column changes (pivot tables, some drawings), the person is told why.

## Constraints
Basic and simple, as the owner asked: charts, pivot tables and macros are kept in the file and not edited.
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Vault files, old formats (`.xls`, `.doc`), the phone and desktop apps.
