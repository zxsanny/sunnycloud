---
loop: 40
branch: dev
---
# In a folder with more than 200 entries, the photo grid shows some folders only after scrolling

The photo grid shows folder tiles above the files. The server lists files and folders together by name, 200 at a time, so a
folder on a later page joins the tiles at the top only when that page is loaded: a person who scrolls the files does not see
it arrive, and the files move down.

Outcome: every folder of the open folder is among the folder tiles from the start, also with thousands of files. The owner
asked for it on 2026-12-24 ("start with folders first in the photo grid").

## Code sections / UI locations for this loop

- Files page and Shared folder page, Photo grid view: `src/web/src/pages/files/FileGrid.svelte`, `gridLayout.ts`
- The listing behind them: `src/web/src/lib/files/folder.svelte.ts`, `GET /api/v1/nodes/{id}/children` and the same route
  under `/api/v1/received-shares/{share_id}`, `src/components/02_tree/src/reader_repo.rs`

## Flagged concerns

| concern | policy/owner | status | severity |
|---------|--------------|--------|----------|
| Full builds and test runs on rig wait for the UPS (N28); the owner said "not yet" to a test branch on GitHub | owner | open | High |
