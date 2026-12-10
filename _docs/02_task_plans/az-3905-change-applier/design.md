# Design: desktop change applier (AZ-3905)

Decisions D23 and D24: `decisions.md`. This file is the working design; the spec holds the acceptance checks.

## Parts

- Module `change_applier/`, apart from the pair worker, so a long upload never holds back server changes.
- `PairLink`: a short lock per pair, shared with the worker, never held during a network call. It covers "is the file still what the entry says" together with the index write and the rename that follow from the answer.
- Inside that lock the worker's `prepare` (`pair_worker/uploads.rs`) looks at the file again (`look(path) == seen`) before it reads the entry and stores `dirty`. Without this it could send old content on top of a revision the applier has just written.

- The lock holds the set of nodes the worker changed on the server since the last poll began (`sent`). A row of one of them may be older than that change, so it waits for the next poll (`Applied::poll_again`). `PairLink::poll_starts` empties the set right before the feed is read.

## Kept rows (D23)

A table of the local index, `(pair_id, node_id)` → the `ChangeItem` as JSON.

- **Take.** The rows of a page are stored for every pair, a newer one replaces an older one; rows and cursor are one transaction. A folder tombstone replaced by a live row keeps a mark "list this folder again".
- **Work.** Only after the feed was read to its end (`has_more = false`), in `seq` order. A finished row is deleted, a blocked one stays. A row is never applied straight after an upload without a poll in between: it may be older than that upload.
- A pair that is paused, held or without a root applies nothing; its rows wait in the table.
- `ResyncRequired`: the rows are deleted together with the write of the new cursor.

## A live row

It is applied only when the entry is clean and the file on disk matches the entry; otherwise it is blocked.

| Case | What happens |
|------|--------------|
| Same revision | Only the name or folder is applied |
| Other revision, same hash | Only the revision is updated |
| Other content | Verified download to a temp file → `seal` (original time) → lock → look again → entry `synced` → `rename_over_in` |
| Unknown node, a new local file with the same hash whose commit may be out | Blocked |
| Name taken by a clean entry of another node that has a row itself | Tried again after that row. In a circle of names one file waits under a temp name |
| Name taken by a clean entry without a row | Blocked: the row that frees the name comes with the next poll |
| Name taken by something that is not in the index | File: blocked. Folder on folder: adopted |
| New folder | Created; its content is listed and stored as kept rows in the same transaction as the folder's entry |
| Folder move | Blocked while an upload below it is in flight; a file refused for good does not block it |
| Parent not known yet, or a move into its own subtree | Tried again after the other rows |
| Known node, parent still unknown at the end of the feed | Moved out of the pair: a local delete through the guard |

## Deletes

- All tombstones and moved-out paths of one run go through `DeleteGuard::evaluate` as one batch.
- Files first, then folders, deepest first. A folder that still holds something stays on disk and loses its node, so the worker creates it again. A new file in a folder deleted on the server never waits for that folder.
- `TrashUnavailable`: the file stays, the entry stays `synced` with a problem. `Locked`: blocked. Tombstone of the pair's own root: nothing is deleted locally, an error is logged.

## Holds

- `ConfirmDeletes`: the held remote paths are looked at again and trashed.
- `RestoreFromServer`, held local deletes: their entries are dropped and they get kept rows, so the next run downloads them; a newer row of the feed wins.
- `RestoreFromServer`, held remote deletes: the files stay and lose their entries, so they are uploaded as new.

## Start

An entry is written before its file gets the name (the watcher's hint must find it), so a stop in between would leave an index that says more than the disk: a new file would look deleted by the user, an old one edited. `begin_write` keeps the old entry in the kept row (`undo`). `recover` keeps the new entry when the file has its name, else it puts the old one back. It answers false while the pair has no root; the watcher, the worker and the applier of the pair may start only after it answered true.

Stale temp files are removed, except one that waits under a temp name for its own row, and one that is the only copy of a `synced` entry whose path is missing: that one is renamed back.

## Not here

Excluded paths are ignored. Names the disk cannot hold: AZ-3918. Polling and the cursor: AZ-3904. Downloads run a few at a time.
