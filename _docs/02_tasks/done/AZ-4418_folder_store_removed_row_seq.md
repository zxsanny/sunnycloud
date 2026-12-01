# Web folder store: an older answer does not bring back a removed row

**Task**: AZ-4418_folder_store_removed_row_seq
**Name**: Folder store removed-row feed position
**Description**: The web folder store remembers the feed position of rows it removed while the folder is open and ignores an older answer or frame for them
**Complexity**: 1 points
**Dependencies**: AZ-3938 (file browser), AZ-3939 (transfer service)
**Component**: 16 web_app
**Tracker**: AZ-4418
**Epic**: AZ-3632 (E-26)
**Ref**: backlog `folder-store-removed-row-seq`, taken while every dependency-ready todo task waits for hardware (OPERATOR_TODO N1, N4, N5; Mac and iPhone later)

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `folder-store-removed-row-seq`

## Problem
`src/web/src/lib/files/folder.svelte.ts` merges rows by "the higher feed position (`seq`) wins", but only for rows it
still holds. When a pushed Change moves a node out of the open folder (or deletes it), the row is removed and its `seq`
forgotten; a PATCH answer for a rename of that node, older than the Change and arriving after it, is then inserted
again, so the listing shows a node that is no longer in the folder until the next reload.

## Outcome
The store remembers the `seq` of rows it removed while the folder is open (bounded to that folder's lifetime) and
ignores an older answer or frame for them.

## Code sections
`src/web/src/lib/files/folder.svelte.ts` (`remove`, `upsert`, `patchNode`), `src/web/src/lib/files/folder.test.ts`.

## Acceptance checks
Unit: a Change moving node N away (seq 9), then a PATCH answer for N (seq 8): N is not listed.

## Needs
none

## Constraints
No client-server polling; the memory is dropped on folder change.

## Status (batch 152, 2026-11-30)
Store side done in `src/web/src/lib/files/folder.svelte.ts`: a `removedAt` map (node id → feed position the row left at),
cleared on open and on a reload that lands; `remove(nodeId, seq?)` records it (ignores a removal older than the held
row); `upsert` removes a row whose parent is another folder or a tombstone at that row's `seq`, and ignores a row not
newer than its removal; `loadMore` drops such page rows; `patchNode` now goes through `upsert` alone. Unit checks in
`folder.test.ts` ("a row it removed while the folder is open", 8 tests; 5 fail on the previous code, including the AC).
Open: `src/web/src/app/realtime.ts:22` (outside this worker's files) still calls `folderStore.remove(frame.nodeId)`
without the frame's `seq`, so a pushed move-away records the held row's position, not the Change's; it must pass
`Number(frame.seq)` for the AC to hold on the realtime path.

Review fixes (batch 152, loop 1, 2026-11-30), all in `src/web/src/lib/files/folder.svelte.ts`:
- F2 bounded memory: a removal is remembered for a row the store held; for a node it did not hold (the realtime feed
  is account-wide) only while a page request (`loadMore`, `reload`) or a PATCH of this client is in flight, and those
  entries are dropped when the last one settles; the map is capped at 5,000 entries, oldest first.
- F6 reload: a reload keeps the memory (only an open drops it) and drops reloaded rows not newer than their removal.
- F5 delete: the delete answer is a bare 204 (no feed position, `openapi.json`), so a PATCH answer for a node this
  client deleted is ignored while the store does not hold that node (until the folder changes).
- Tests: `src/web/src/lib/files/folder.removed.test.ts` (the removed-row tests moved out of `folder.test.ts`, plus 7
  new, all failing on the previous code) and `src/web/src/app/realtime.applyChange.test.ts` (10,000 Changes for other
  folders leave the memory empty). The `realtime.ts` open item above is done (`Number(frame.seq)` is passed).
