---
kind: queue-item
order: 540
source: operator, chat 2026-12-19 ("near 400 GB on Google Drive, move them to rig")
origin: operator
severity: medium
depends_on: []
status: claimed
loop: 9
branch: loop/9-admin-folder-import
created: 2026-12-19
---
# The server owner imports a folder on the server into a person's files

## Problem
The only way to get files into sunnycloud is an app that uploads them (web, desktop sync, phone). Moving a large existing
collection (the owner's ~400 GB from Google Drive, a Takeout archive, an old disk) means downloading it to a machine with a
screen and uploading it again through that machine's line. On rig, which has no screen, the desktop sync app cannot be
given a folder (the settings window picks folders through the system's folder dialog, `desktop_linux_package.md`).
Copying files into `blobs/` by hand is not an option: only 04 blobstore writes there, encrypted, and the tree and quota would
not know about them.

## Outcome
On the server: `sunnycloud admin import <folder> --account <account id> [--into "<path in their files>"]`. It copies every file
under `<folder>` into that person's files, the way an upload does: encrypted by 04, committed through 02's tree, counted
in their space, thumbnails queued by 08. It prints progress (files and bytes done of the total, time left) and ends with a
list of skipped files, each with its reason. Run again, it skips what is already there, so a stopped import goes on
where it stopped. The source folder is only read.

## Code sections
`src/server/src/commands/admin.rs` and `dispatch.rs` (the new command), the upload path of 03 transfer and the
`TreeCommit` port of 02 tree (an in-process ingest that uses the same ports, no second writer of the tree), 07a quota,
08 media jobs (enqueue as after an upload), `_docs/04_deploy/rig_runbook.md` (how to run it next to rclone).

## Acceptance checks
Unit tests of the core logic only (owner, 2026-12-02): the plan of one run, given the source listing and what the
person already has. Each file is new, already there (same size and modification time: skipped, D2), or skipped with a reason (a name
sunnycloud refuses, a link that points outside the folder, not readable, no space left). The space check refuses the
start when the total does not fit, before any byte is written.

## Needs
none

## Constraints
- Never into a vault: vault content is encrypted on the person's devices, and the server cannot do that.
- Follows no link (each is skipped, D3); writes nothing in the source folder.
- The space check runs first; a run that would go over the person's limit does not start.
- Files arrive with their modification time from the source.
- Docs, Sheets and Slides from Google are already ordinary files by the time this command sees them (rclone exports them).
