# Shared Word file on the server, with a trial save

**Task**: AZ-4775_shared_word_on_the_server
**Name**: Shared Word file on the server, with a trial save
**Complexity**: 5 points
**Dependencies**: AZ-4764, AZ-4771
**Component**: 22 live_edit
**Tracker**: AZ-4775
**Epic**: AZ-4763

## Problem
A docx file can only be downloaded.

## Acceptance Criteria
**AC-1**: Two people edit one document at once and end with the same document as the server.
**AC-2**: The server saves the file; a trial save during editing finds an edit that cannot be saved before people go on for long.
**AC-3**: What nobody touched is still in the file.

## Constraints
**Waits for the owner**: the package's own save is TypeScript and needs a JavaScript runtime (Bun) in the separate process; the other way is to add the missing cases to its Rust save (`decisions.md`, Result of the proof).
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Vault files, old formats (`.xls`, `.doc`), the phone and desktop apps.
