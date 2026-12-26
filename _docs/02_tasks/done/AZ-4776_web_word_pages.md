# Word in the browser: pages, typing, selection

**Task**: AZ-4776_web_word_pages
**Name**: Word in the browser: pages, typing, selection
**Complexity**: 5 points
**Dependencies**: AZ-4775
**Component**: 16 web_app
**Tracker**: AZ-4776
**Epic**: AZ-4763

## Problem
A docx file can only be downloaded.

## Acceptance Criteria
**AC-1**: A double click opens a docx file and shows it as pages.
**AC-2**: Typing shows at once and does not wait for the network; changes of other people appear without a reload.
**AC-3**: The engine loads only when a docx file is opened, under `deploy/compose/csp.txt`, and is kept by the browser cache.

## Constraints
About 6.9 MB on the first opening (`decisions.md` D3).
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Vault files, old formats (`.xls`, `.doc`), the phone and desktop apps.
