# Excel in the browser: engine in a worker, painted grid

**Task**: AZ-4773_web_excel_grid
**Name**: Excel in the browser: engine in a worker, painted grid
**Complexity**: 5 points
**Dependencies**: AZ-4772
**Component**: 16 web_app
**Tracker**: AZ-4773
**Epic**: AZ-4763

## Problem
An xlsx file can only be downloaded.

## Acceptance Criteria
**AC-1**: A double click opens an xlsx file and shows its sheets, cells, widths, colours, merged cells and numbers as formatted.
**AC-2**: Changes of other people appear without a reload.
**AC-3**: The engine loads only when an xlsx file is opened, in a worker, under `deploy/compose/csp.txt`.
**AC-4**: A large sheet scrolls without freezing the page.

## Constraints
The grid is ours, in the colours of the design tokens, light and dark. Reuse `src/web/src/lib/live/` for the connection.
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Vault files, old formats (`.xls`, `.doc`), the phone and desktop apps.
