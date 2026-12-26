# Contract: folder-import (the operator's import of a server folder into one person's files)

**Component**: 03_transfer
**Producer task**: AZ-4718 (`_docs/02_tasks/done/AZ-4718_admin_folder_import.md`)
**Consumer tasks**: AZ-4718 (12 operator CLI `admin import`); the queued Google Drive import (`_docs/02_tasks/backlog/google-drive-import.md`) reuses `plan` and `import_file` with its own source walk
**Version**: 1.1.0
**Status**: active
**Last Updated**: 2026-12-26

## Purpose

Copy a folder that is already on the server (for example one `rclone` fetched from Google Drive) into one person's files,
so that their devices sync it like any upload. The caller walks the folder and hands its entries over; 03 plans them
against the person's tree and writes every file through its own upload and commit (`upload_service.md`,
`commit_service.md`), so the tree keeps one writer and the quota, the blob store, the feed and the media jobs behave as for
a device upload. Signatures: `contracts::transfer::import` (`FolderImport`).

## Shape

| Method | Behaviour | Errors (stop the run) |
|---|---|---|
| `plan(account, target, entries)` | `target` is a `/`-separated path below the root, empty for the root. Reads the target and every existing folder the source's folders reach (live children, by the tree's name key) and the person's quota view. Writes nothing. Returns the folders to create, the files to write (each new, or a new revision of an existing file), the count of files already there and the skipped entries with their reasons | `AccountNotFound`, `TargetInvalid`, `TargetNotAFolder`, `TargetInVault`, `NoSpace{needed, free}` |
| `prepare(account, plan)` | Creates the target and the planned folders that are missing, each found again by name key first; returns the files with their folder ids | `AccountNotActive`, `TreeChanged(path)` (a file where a folder goes, a parent deleted meanwhile) |
| `import_file(account, file, body, progress)` | Size 0: staged and committed as a one-entry batch. Otherwise: `start_upload` under a key derived from the path, size, modification time, folder and replaced revision (so an interrupted run resumes the same session), blocks of 2 MiB read from `body`, only the blocks the session still needs sent, `commit_upload` with device label `import`, `client_mtime` = the source time and `import_hint`. `progress` gets the bytes of each block read | `QuotaExceeded`, `StorageFull`, `Busy` (the session cap the person's devices share, or overload), `AccountNotActive`, `TreeChanged`, `Unexpected` |

`import_file` outcomes: `Imported`, `ConflictCopy` (the file changed in the person's tree after the plan; the import is kept
beside it), or `Skipped(reason)`.

## Rules

| # | Rule |
|---|---|
| 1 | **Already there**: a source file whose name meets a live file of the same size and the same modification time to the second is not written (sources and the tree keep different precision). A different size or time becomes a new revision of that file, with the file's current revision as base. |
| 2 | **Skips, the run goes on**: a link (never followed, also when it takes the place of a file or folder after the walk: the caller opens each file level by level without following links), an entry the walk could not read, a name the tree refuses, a second name equal to an earlier one for the tree (the first wins), a file where a folder goes or the reverse, anything in a vault (only the person's devices can encrypt it), anything under a skipped folder, and a file that changed or failed while it was read (the session is aborted; a later run tries again). |
| 3 | **Space**: the bytes of the files to write must fit in `effective_limit − used − reserved`: what running uploads hold is not free (AZ-4733). Close to the limit, the reservation of an interrupted run's own session counts against its re-run until that session expires or is aborted. |
| 4 | **Receipts**: a `NothingToSend` answer to a file the plan writes is the commit receipt of an earlier run under the same key (the person deleted the file since); the file is written again under a fresh key. |
| 5 | **A resumed session whose blocks no longer match** (the source was rewritten with the same size and time) is aborted and the file skipped as changed, not the run stopped. |
| 6 | **One file at a time**: the upload session cap is shared with the person's devices. |
| 7 | **Devices see the import at their next read**: the CLI process has no feed wake to the running `serve`, so a waiting long poll answers at its timeout (at most 55 s). |

## Change Log

| Version | Date | Change | Author |
|---|---|---|---|
| 1.0.0 | 2026-12-19 | Initial contract | AZ-4718 |
| 1.1.0 | 2026-12-26 | Rule 2: a link put in place after the walk is not followed. Rule 3 follows the code since AZ-4733: reservations are not free space | AZ-4718 |
