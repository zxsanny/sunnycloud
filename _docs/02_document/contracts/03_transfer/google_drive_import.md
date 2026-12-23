# Contract: google-drive-import (a person copies their Google Drive into their files)

**Component**: 03_transfer
**Producer task**: AZ-4723 (`_docs/02_tasks/done/AZ-4723_google_drive_import_job.md`)
**Consumer tasks**: AZ-4723 (11 routes under `/api/v1/imports/google-drive/runs`), AZ-4724 (keep in sync), AZ-4725 (progress frames), AZ-4726 (the web page)
**Version**: 1.7.0
**Status**: active
**Last Updated**: 2026-12-22

## Purpose

A person who connected Google Drive (AZ-4722, `DriveAccess`) copies the whole Drive or chosen folders into a folder of
their files. A background job of 03 lists the Drive, plans the run with the folder import's plan (`folder_import.md`)
and writes each file with its `import_file`: one copy path. Nothing is ever written to Google Drive.

## Shape

`contracts/src/transfer/google_drive.rs`:

- `DriveImportService` (session callers): `start(principal, DriveImportChoices)`, `act(principal, DriveRunAction)`,
  `current(principal)` (the active run, else the latest one; `None` when the person never started one). `act` works
  on the same run.
- `DriveImportChoices { folders (Google ids, empty = whole Drive), include_shared, target, keep_in_sync }`;
  `keep_in_sync` is the run's live setting (AZ-4724).
- `DriveRun { id, state, failure, choices, files_total, bytes_total, free_bytes, files_done, bytes_done,
  already_there, skipped, first_skipped, started_at, finished_at }`; `first_skipped` is the same list as the
  progress's (below), so the REST first load and the frames show the same skipped files (AZ-4726, decision D18); `DriveRunState`: planning, running, paused, syncing, done,
  cancelled, failed (`is_active`: planning, running, paused, syncing); `DriveRunFailure`: no_space {needed, free}, quota_exceeded, storage_full, reconnect_needed, disconnected,
  target_in_vault, target_not_a_folder, tree_changed, account_not_active, listing_refused, drive_too_large.
- `DriveRunAction`: pause, resume, cancel, sync_on, sync_off.
- `DriveImportError`: FeatureOff, NotConnected, ReconnectNeeded, ProviderUnavailable, StateConflict, NoRun,
  TargetInvalid, FolderInvalid, FolderNotFound, Unexpected.
- `DriveImportService::folders(principal, parent: Option<&str>) -> Vec<DriveFolderEntry { id, name }>` (AZ-4731): the
  folders directly inside `parent` (`None`: the top of My Drive), not trashed, sorted by name, read from Google with
  the person's token at each call, nothing kept. `FolderInvalid` (an id that is not 1-256 letters, digits, `-`, `_`)
  before any call to Google; `FolderNotFound` when Google has no such folder or refuses it.
- `DriveImportNotifier` (AZ-4725): `notify(DriveImportProgress)`, `subscribe()` → `DriveImportSubscription::next()`.
  `DriveImportProgress { account, run, state, failure, files_total, files_done, bytes_total, bytes_done, free_bytes,
  time_left, skipped, first_skipped }` (`free_bytes` as the run's: the space the plan was checked against), `first_skipped` at most `DRIVE_PROGRESS_SKIPPED_MAX` (100) `DriveSkippedFile { path,
  reason }` in plan order.

## Rules

1. One run per person at a time: `start` while a run is planning, running, paused or syncing is `StateConflict`. `start`
   asks `DriveAccess` for a token first, so an import that is off, a missing connection and a refused one are
   refused before a run exists. A chosen folder id that no Drive id can be is `FolderInvalid`, before anything else
   (AZ-4731).
2. The job plans: a run starts in `planning`; the job lists the Drive (Drive API v3 `files.list`, trashed files
   left out, the person's own files unless `include_shared`) and plans it against the target. The space check comes
   before any copy: new bytes above the free space end the run `failed` with `no_space {needed, free}`.
3. Each Drive file becomes one entry of the folder import's plan: binary files keep their name, size and Google's
   modification time; Google Docs, Sheets, Slides and Drawings become `.docx`, `.xlsx`, `.pptx`, `.png` (Drive
   `files.export`); every other Google type, a shortcut and a file whose owner blocks downloads is skipped with its
   reason. A file copied by an earlier run is already there while Google's `md5Checksum` (binary files) or its
   modification time and size (Google types) are unchanged; a changed one becomes a new revision.
4. Pause (planning or running), resume (paused) and cancel (planning, running, paused or syncing); rule 9 adds
   the sync actions; any other pair is `StateConflict`. The job looks at the state between files: a pause or a cancel takes effect after the files
   under way.
5. The run's planned files are stored; the job copies up to four at once, each file once (AZ-4755), and the run
   is done after the last of them. A file that takes longer than the job's cycle does not hold up the others. A failure
   that ends the run lets the files under way finish. A restarted server goes on with the first files not yet done, and a file whose
   commit landed before the restart is counted, never copied again.
6. Disconnecting Google Drive ends a running run `failed: disconnected` at its next file; the copied files stay. The
   job asks `DriveAccess` for a token each time it takes the run up (at most `google_drive_import_cycle_budget`
   apart), so a disconnect whose revocation at Google failed still ends the run within one cycle.
7. Google busy (429, 5xx, no answer) makes the job try again at its next cycle; Google refusing the listing (any other
   status) or answering in a shape the server does not read ends the run `failed: listing_refused`. A file Google
   refuses is skipped with its reason; the run goes on.
8. Keep in sync (AZ-4724). The change token (`changes.getStartPageToken`) is taken when planning starts and kept on
   the run. After the last file a run with `keep_in_sync` goes `syncing` (else `done`); the job reads
   `changes.list` from the token every `google_drive_sync_interval`. Inside the chosen folders a new file is copied,
   a changed one (rule 3) becomes a new revision of the same file, a file or folder Drive moved or renamed is moved
   or renamed here; moved out, trashed or removed stays here. A folder not seen before appearing inside, or a token
   Google refuses, makes a re-plan (rule 3: only what is new or changed is copied). Files to copy move the run to
   `running` and back to `syncing`. Shared files new to the person and new Forms, Sites or shortcuts wait for a
   new run.
9. Actions: `sync_off` ends a syncing run `done` and clears the flag of a planning, running or paused one; `sync_on`
   sets it, or brings a `done` run back to `syncing` from its token; pause and resume apply to planning and running;
   cancel also ends a syncing run. Any other pair is `StateConflict`.
10. The account erase (`AccountLifecycleHook::erase_batch`) deletes the account's runs, their planned files and the
   record of what was copied, within its row limit.
11. Progress (AZ-4725). 03 announces a run's progress after the commit that made it: at once when its state changes
   (the person's start and actions, and the job's own changes), and about once a second while it copies, never more
   often but for one at the end of each of the job's copy steps, so the last files of a step are not held back to the
   next. Each announcement is the whole picture, so one a subscriber misses is made good by the next. `time_left` is
   the rest of `bytes_total` at the pace of the copy since the job took the run up this time (`None` before the first
   copied byte, and outside `running`). 11 pushes each announcement to the sockets of `account` only, as the
   realtime frame `DriveImport` (`../11_http_api/realtime.md`); the REST `current` stays the first load.

12. Chosen folders (AZ-4731). A chosen folder id the listing does not have as a folder (deleted, trashed, no longer
   shared) is a skipped entry `Google Drive folder <id>` with the reason "the folder is no longer in your Google
   Drive"; the other chosen folders are planned as before.
13. The ceiling of a read (AZ-4756, owner's decision D65). A listing holds at most 500,000 items and 5,000 pages; one
   that has more ends the run `failed: drive_too_large`, and a next page that is the page just read ends it
   `failed: listing_refused`. The listing is always the whole Drive with the files shared with the person, whatever
   folders are chosen, so choosing folders does not make a larger Drive fit. A change list past the same ceiling, or
   with such a page, plans the run again, which copies only what is new or changed. The text of a fault, which is
   logged, names a file by its folder's id and size or its number in the plan, and an unreadable answer by line and
   column: never a file name or a path.

## Change Log

| Version | Date | Change | Task |
|---------|------|--------|------|
| 1.0.0 | 2026-12-20 | First version | AZ-4723 |
| 1.1.0 | 2026-12-20 | `current` prefers the active run; the token per claim (rule 6); `listing_refused` (rule 7); the account erase (rule 8) | AZ-4723 |
| 1.2.0 | 2026-12-20 | Keep in sync: `keep_in_sync`, `syncing`, `sync_on`, `sync_off` (rules 8, 9) | AZ-4724 |
| 1.3.0 | 2026-12-20 | Progress announcements: `DriveImportNotifier`, `DriveImportProgress` (rule 11); rule 1 names `syncing` | AZ-4725 |
| 1.3.1 | 2026-12-20 | Rule 11: one more announcement at the end of each copy step of the job | AZ-4725 |
| 1.4.0 | 2026-12-20 | `DriveRun.first_skipped`, `DriveImportProgress.free_bytes`: the page shows the skipped files and the space check from either source (decision D18) | AZ-4726 |
| 1.5.0 | 2026-12-20 | The folder picker: `DriveImportService::folders`, `DriveFolderEntry`, `FolderInvalid`, `FolderNotFound`; a missing chosen folder is a skipped entry (rule 12) | AZ-4731 |
| 1.6.0 | 2026-12-22 | Up to four files copied at once (rules 4 and 5) | AZ-4755 |
| 1.7.0 | 2026-12-22 | `drive_too_large`: a listing stops at 500,000 items; no names in fault texts (rule 13) | AZ-4756 |
