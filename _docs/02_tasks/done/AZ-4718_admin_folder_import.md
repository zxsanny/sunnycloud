---
loop: 9
branch: loop/9-admin-folder-import
---
# The server owner imports a folder on the server into a person's files

**Task**: AZ-4718_admin_folder_import
**Name**: Admin folder import
**Description**: `sunnycloud admin import <folder> --account <account id> [--into <path>]` copies a server folder into a person's files through the upload and commit path.
**Complexity**: 5 points
**Dependencies**: None
**Component**: 03 transfer (new `FolderImport`), 12 operator CLI (the command), contracts
**Tracker**: AZ-4718
**Epic**: AZ-3647 (E-22)

## Problem
A large existing collection (the owner's ~400 GB from Google Drive, fetched by rclone onto rig) can only come in through
an app that uploads it, so it is downloaded to a machine with a screen and sent again over that machine's line. On rig
the desktop sync app cannot be given a folder. Plan: `_docs/02_task_plans/admin-folder-import/` (problem, ACs,
decisions D1-D6, scenarios).

## Outcome
- On the server: `sunnycloud admin import <folder> --account <account id> [--into "<path>"]`, beside a running `serve`.
- Files arrive as uploads do: encrypted, counted in the person's space, thumbnails queued (bulk priority), history shows
  the device "import", the source modification time kept.
- Progress at least every 10 s; at the end, totals and every skipped file with its reason. A re-run skips what is there.

## Scope
### Included
- Contracts: `FolderImport` port (`plan`, `import_file`) and its types in `contracts/src/transfer/import.rs`
  (additive); `TreeService` port handed to 03 for `create_folder`.
- 03 transfer: the pure planner (`import/plan.rs`) and `PgFolderImport` over 03's own upload and commit.
- 12 operator CLI: the `admin import` command (walk with lstat, call `plan`, loop `import_file`, progress, outcome);
  key ring loaded first; wiring in `root/`.
- Docs: `contracts/12_operator_cli/operator_command_surface.md` (version bump, change log), 03 and 12 component docs,
  `module-layout.md` (03 imports `TreeService`), `_docs/04_deploy/rig_runbook.md` (rclone then import).
### Excluded
Vaults; deleting anything; Google Drive (`google-drive-import`); an HTTP or web surface; parallel uploads.

## Acceptance Criteria
**AC-1 (IMP-1)**: Given a source of N regular files, when the import runs, then imported + already there + skipped = N.
**AC-2 (IMP-2)**: Given an import that finished, when it runs again with nothing changed, then 0 files are uploaded and all N are "already there".
**AC-3 (IMP-3)**: Given a file at the same path with another size or modification time, then it is uploaded as a new revision of that node (no new node).
**AC-4 (IMP-4)**: Given new bytes above limit − used, then the run is refused before any write, naming needed and free bytes, exit non-zero.
**AC-5 (IMP-5)**: A link, a refused name, an unreadable file, a file/folder clash and a case clash are each skipped with their reason; the rest is imported.
**AC-6 (IMP-6)**: A target inside a vault is refused before any write (usage error).
**AC-7 (IMP-7)**: A progress line at least every 10 s: files and bytes done of the total.
**AC-8 (IMP-8)**: An imported file's `client_mtime` equals the source mtime to the second.

## Non-Functional Requirements
**Reliability**: one file at a time (the person's open-session cap is shared with their devices); an interrupted run loses nothing committed and a re-run resumes the partly sent file.

## Unit Tests
| AC | test |
|----|------|
| AC-1, AC-2, AC-3 | planner: new / already there (size+mtime to the second) / changed → new revision of the existing node; totals add up |
| AC-4 | planner: needed > limit − used → refusal with both numbers, no actions |
| AC-5 | planner: link, refused name, unreadable, file over folder, folder over file, case clash → skipped with reason |
| AC-6 | planner: vault target → refusal |

## Blackbox Tests
None (owner 2026-12-02: only core logic is tested). AC-7 and AC-8 are checked at the smoke by a real import on the local stack.

## Constraints
- One writer of the tree: only `start_upload` / `put_block` / `commit_upload` and `create_folder`; no SQL or blob I/O outside their owners.
- No business rule in the CLI crate (`12_operator_cli/description.md:7`).
- Never into a vault. The source folder is only read; no link is followed.

## Risks & Mitigation
**Risk 1: devices do not see new files at once** — the feed wake is in-process in `serve`; they see them at their next read (≤ the long-poll limit). Accepted (problem.md).
**Risk 2: a full 400 GB run is not measured by a test** — accepted-risk; the owner's first real run is the measure.

## Flagged concerns
| concern | policy/owner | status | severity |
|---|---|---|---|
| Placement of the import logic | 12 doc:5,7 | resolved (D1) | medium |
| Throughput of a 400 GB run untested | owner 2026-12-02 | accepted-risk | low |

## Contract
Producer: `contracts/src/transfer/import.rs` (new `FolderImport`), `operator_command_surface.md` (new command). Consumers: 12 operator CLI; later `google-drive-import`.
