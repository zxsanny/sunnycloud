---
kind: queue-item
order: 500
source: cumulative review of batches 149-151 (after finding 2)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-11-30
scanned:
---
# The folder store does not re-insert a row from an answer older than its removal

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
