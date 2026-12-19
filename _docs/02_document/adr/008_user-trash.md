# ADR-008: User trash with self-service restore

- **Status**: Accepted (owner, 2026-12-18: 30-day default, delete forever in v1, Trash before the production deploy)
- **Date**: 2026-12-18
- **Deciders**: the project owner
- **Supersedes**: the "no user trash" part of ADR-005 (version history stays out of scope)
- **Superseded by**: —

## Context

A user who deletes something by mistake today has to ask the operator, who can restore single files with
`sunnycloud admin restore` (`src/server/src/commands/admin.rs:109-121`, `src/components/02_tree/src/restore.rs`) within the
blob retention window (7 days by default). The web Files page shows the vault as an ordinary folder, so one click deletes
the account's only vault, and nothing lets the user bring it back or make a new one: `vaults` is unique per account and its
row lives until the root node is purged 90 days later (`migrations/20261113120000_cascade_vault_on_root_purge.up.sql`).

ADR-005 rejected a user trash because it "needs trashed-bytes quota accounting, a second retention clock and UI in four
client families" (line 36). The owner reversed that on 2026-12-18 ("then we need to implement Trash feature").

What exists already:

- A delete only stamps `deleted_at` on one node (`02_tree/src/node_repo.rs:72-75`); a folder's descendants are marked
  later by the cascade janitor with the janitor's own time and no feed position (`maintenance_repo.rs:22-38`, MARK_CHILDREN
  binds the claim's `now`), so today "deleted with the folder" cannot be told from "deleted on its own".
- The deleted file's bytes stop counting at delete time; its blob is queued for collection at `now + retention`
  (`shared/config/src/table.rs:205`, 7d, 0 to 90d). Tombstones are purged after `tombstone_horizon` (90d to 365d).
- Shares survive a tombstone and are removed at purge (`ON DELETE CASCADE`).
- The desktop puts remote deletes in the OS trash and takes a node that comes back live as a new file
  (`desktop/daemon/src/change_applier/pass.rs:128-136`), so a restore reaches it with no desktop change.

## Decision

1. **One clock.** An item is in the trash while its contents still exist: from its delete until `retention` has passed.
   No second retention setting. The default of `retention` goes from 7 days to 30 days (range 0 to 90 days unchanged).
2. **Quota.** Trashed bytes do not count, as today. The disk holds up to `retention` worth of deleted bytes on top of the
   quotas.
3. **What the trash lists.** The cascade copies the folder's `deleted_at` to its descendants (one SQL change). The trash
   lists a deleted node whose parent is live or has another `deleted_at`: what the user deleted, not a folder's contents.
4. **Restore.** Revives the node and every descendant with the same `deleted_at`, with the same node ids (vault crypto
   binds the file id; shares stay attached); takes their blobs out of the collection queue (`reinstate_in_tx`); counts
   their bytes again (refused over quota); gives each revived node a feed position. A taken name gets a conflict-copy name
   (`revive_node`, one naming rule); a deleted parent puts the item in the root `Restored` folder (`Placement::Restored`).
   A restore is refused past a size limit per transaction or batched; it must lose cleanly to the sweeper at the window
   edge.
5. **Delete forever and empty the trash.** Blobs due now (`Due::Now`, as for account deletion) and an `erased` mark that
   hides the node from the trash; the rows still wait for the horizon, so the feed guarantees stay. Shares end at once. On a
   vault root the same transaction deletes the `vaults` row, which frees the slot for a new vault. Built (AZ-4699) as one
   port, `ErasedNodesHook`, that 06 and 20 implement and 02 calls inside its transaction, so 02 writes no table of
   theirs; a folder erased before the cascade reached its contents passes its mark to them.
6. **Clients.** A Trash page on the web in v1; inside the vault only the vault itself is listed (names are encrypted).
   Desktop needs nothing; Android and iOS get it later.
7. **Operator restore** stays for files beyond the user's reach (a file the user removed forever is gone for both).

## Alternatives Considered

| Alternative | Why not |
|-------------|-----------------|
| A separate trash window shorter or longer than `retention` | Two clocks for one fact; ADR-005 named this cost. |
| Count trashed bytes in quota | Needs a second usage counter and a "trash is full" path; the operator already sizes the disk for retention. |
| A trash table of its own | The tombstone rows already hold everything; one more table to keep in step. |
| Restore only files (reuse operator restore as is) | Does not bring back a folder or the vault, which is the case that started this. |

## Consequences

- `restrictions.md:17,38` and `acceptance_criteria.md:122` change; new acceptance criteria for listing, restore, delete
  forever and the vault.
- The cascade and restore must give revived descendants feed positions; today the cascade writes none.
- A longer default `retention` keeps deleted bytes on disk longer; the operator sees it in the disk plan.
- A file is listed only while its content still waits for collection, until its own due time: content deleted before
  the longer retention keeps its earlier due time (AZ-4698 review).
- Transitional: folders deleted before this release had their contents marked with the cascade's own time, so they
  restore empty and their contents are listed as separate items. Nothing is lost.
- v1 limits: a folder restore needs every file's content (one collected file refuses the whole restore), and it runs in
  one transaction under the account lock, one reinstate per file.
- Delete forever (AZ-4699 review): erasing a vault root also erases every deleted member of the vault, because the
  vault row's removal clears `vault_id` on its members. v1 leaves thumbnails of erased files, and links on children a
  late cascade marks, until the tombstone purge; neither can be opened.

## Notes

Second opinion (independent agent, 2026-12-18) agreed on one clock, no quota, same ids, web first, and named the
riskiest part: a large folder restore racing the sweeper and the cascade, and re-downloading on every desktop.

Rough size before tasks are written: 13 to 21 points (server listing, folder restore, delete forever, web page, vault page
link). Version history stays out of scope (`_docs/02_tasks/backlog/file-history-and-trash.md`).
