# Contract: google-drive-import (a person copies their Google Drive into their files)

**Component**: 03_transfer
**Producer task**: AZ-4723 (`_docs/02_tasks/todo/AZ-4723_google_drive_import_job.md`)
**Consumer tasks**: AZ-4723 (11 routes under `/api/v1/imports/google-drive/runs`), AZ-4724 (keep in sync), AZ-4725 (progress frames), AZ-4726 (the web page)
**Version**: 1.0.0
**Status**: active
**Last Updated**: 2026-12-20

## Purpose

A person who connected Google Drive (AZ-4722, `DriveAccess`) copies the whole Drive or chosen folders into a folder of
their files. A background job of 03 lists the Drive, plans the run with the folder import's plan (`folder_import.md`)
and writes each file with its `import_file`: one copy path. Nothing is ever written to Google Drive.

## Shape

`contracts/src/transfer/google_drive.rs`:

- `DriveImportService` (session callers): `start(principal, DriveImportChoices)`, `act(principal, DriveRunAction)`,
  `current(principal)`.
- `DriveImportChoices { folders (Google ids, empty = whole Drive), include_shared, target }`.
- `DriveRun { id, state, failure, choices, files_total, bytes_total, free_bytes, files_done, bytes_done,
  already_there, skipped, started_at, finished_at }`; `DriveRunState`: planning, running, paused, done, cancelled,
  failed; `DriveRunFailure`: no_space {needed, free}, quota_exceeded, storage_full, reconnect_needed, disconnected,
  target_in_vault, target_not_a_folder, tree_changed, account_not_active.
- `DriveImportError`: FeatureOff, NotConnected, ReconnectNeeded, ProviderUnavailable, StateConflict, NoRun,
  TargetInvalid, Unexpected.

## Rules

1. One run per person at a time: `start` while a run is planning, running or paused is `StateConflict`. `start`
   asks `DriveAccess` for a token first, so an import that is off, a missing connection and a refused one are
   refused before a run exists.
2. The job plans: a run starts in `planning`; the job lists the Drive (Drive API v3 `files.list`, trashed files
   left out, the person's own files unless `include_shared`) and plans it against the target. The space check comes
   before any copy: new bytes above the free space end the run `failed` with `no_space {needed, free}`.
3. Each Drive file becomes one entry of the folder import's plan: binary files keep their name, size and Google's
   modification time; Google Docs, Sheets, Slides and Drawings become `.docx`, `.xlsx`, `.pptx`, `.png` (Drive
   `files.export`); every other Google type, a shortcut and a file whose owner blocks downloads is skipped with its
   reason. A file copied by an earlier run is already there while Google's `md5Checksum` (binary files) or its
   modification time and size (Google types) are unchanged; a changed one becomes a new revision.
4. Pause (planning or running), resume (paused) and cancel (planning, running or paused); any other pair is
   `StateConflict`. The job looks at the state between files: a pause or a cancel takes effect after the file under
   way.
5. The run's planned files are stored; a restarted server goes on with the first file not yet done, and a file whose
   commit landed before the restart is counted, never copied again.
6. Disconnecting Google Drive ends a running run `failed: disconnected` at its next file; the copied files stay.

## Change Log

| Version | Date | Change | Task |
|---------|------|--------|------|
| 1.0.0 | 2026-12-20 | First version | AZ-4723 |
