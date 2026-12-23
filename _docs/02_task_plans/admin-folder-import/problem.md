---
loop: 9
branch: loop/9-admin-folder-import
source: queue_item.md (operator, chat 2026-12-19)
---
# Problem: the server owner imports a folder on the server into a person's files

The owner has ~400 GB on Google Drive to bring into sunnycloud on rig. Today every file must come in through an app that
uploads it (web, desktop sync, phone), so a large collection is downloaded to a machine with a screen and uploaded
again over that machine's line; on rig, which has no screen, the desktop sync app cannot be given a folder. The loop adds
`sunnycloud admin import <folder> --account <account id> [--into "<path>"]`: run on the server (next to rclone, which fetches
Drive into a local folder), it copies every file under `<folder>` into that person's files through the same upload and
commit services an upload uses (03 transfer `UploadService` / `CommitService` with 02's `TreeCommit` and the late commit
effects, so 04 encrypts, 07a counts, 08 queues thumbnails with `import_hint`). No second writer of the tree.

Who: the server owner (operator), at the server's shell, while `serve` keeps running. How often: rarely, for a move of
a whole collection; re-run after an interruption.

## Code sections / UI locations for this loop
From the queue item (operator-approved, 2026-12-19): "`src/server/src/commands/admin.rs` and `dispatch.rs` (the new
command), the upload path of 03 transfer and the `TreeCommit` port of 02 tree (an in-process ingest that uses the same
ports, no second writer of the tree), 07a quota, 08 media jobs (enqueue as after an upload),
`_docs/04_deploy/rig_runbook.md` (how to run it next to rclone)."

## Behaviour decided (defaults, reversible; see decisions.md)
- A file already at the same path with the same size and modification time is skipped without reading it; with a
  different size or time it is uploaded as a new revision of that file (content equal by hash: no new revision).
- Symbolic links are never followed: each is skipped with the reason "a link".
- A name sunnycloud refuses, an unreadable file, or a file whose place is taken by a folder (or the reverse) is skipped
  with its reason; the run goes on.
- Folders are created as needed, empty ones included.
- Runs while `serve` runs. Open devices and pages see the new files at their next feed read (the wake-up of held reads
  is inside the serving process); nothing new is built for that.
- History shows the change as made by the device "import".

## Flagged concerns
| concern | policy / owner | status | severity |
|---|---|---|---|
| Where the import's orchestration lives (CLI crate vs a component service) | `coderule.md` thin delivery, composition root "wiring only" | open (decision before implement) | medium |
| Throughput of a 400 GB run is not measured by a test | owner 2026-12-02: only core logic is tested | accepted-risk | low |

## Out of scope
Vaults (content is encrypted on devices). Deleting anything in the person's files. Google Drive itself (rclone fetches;
`google-drive-import` is a later item). A web or HTTP surface.
