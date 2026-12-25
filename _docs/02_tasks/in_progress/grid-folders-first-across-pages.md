---
loop: 40
branch: dev
---
# The photo grid shows every folder of the open folder from the start

**Task**: grid-folders-first-across-pages
**Description**: In the grid, all folders stand above the files at once, also when the folder has thousands of entries
**Complexity**: 3 points
**Dependencies**: None
**Component**: 02 tree, 11 http_api, 16 web_app
**Tracker**: none (queue item)

## Acceptance Criteria

- **AC-1**: Given a folder of 1,000 files and a folder whose name sorts last, when the photo grid opens, then that folder is
  among the folder tiles before any scrolling, and scrolling to the end adds no folder tile.
- **AC-2**: Given the same folder opened through a share, then the same holds, and a vault below it stays left out.
- **AC-3**: `GET .../children?kind=folder` answers only live folders in name-key order with the same cursor and limits; any
  other `kind` is a 400 for that field; without `kind` the answer is as before.
- **AC-4**: A folder that is created, renamed, deleted or moved by another device while it stands beyond the loaded page
  changes in the grid at once; it is never shown twice once its page loads.
- **AC-5**: When reading the folders fails, the grid still shows the loaded page, and folders come with their pages.

## Excluded

The order of the list view; the vault page (it reads its whole folder anyway).

## Contract

`contracts/02_tree/tree_reader.md` 1.6.0 (`list_folders`), the children routes in `contracts/11_http_api/api_v1_surface.md`.

## Flagged concerns

| concern | policy/owner | status | severity |
|---------|--------------|--------|----------|
| The full suite and the local stack smoke wait for the owner's word (rig's UPS, N28) | owner | open | High |
