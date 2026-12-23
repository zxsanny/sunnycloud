---
loop: 26
branch: loop/26-vault-like-folder
---
# The open vault selects and opens like a regular folder

**Task**: AZ-4761_vault_like_a_regular_folder
**Name**: The open vault selects and opens like a regular folder
**Description**: The list of an open vault takes clicks, keys and touch as the Files page does, and several items are moved or deleted together.
**Complexity**: 3 points
**Dependencies**: AZ-4701, AZ-4754
**Component**: 16 web_app
**Tracker**: AZ-4761
**Epic**: AZ-4473

## Problem
Owner, 2026-12-23: "make vault work in the same way as regular folder - open in double click, select in click + shift and
control". Today one click on a name in the vault opens the folder or downloads the file at once, and nothing can be selected.

## Behaviour
As AZ-4701 on the Files page, with the same code (`browseHandlers`, `Selection`, `SelectionBar`): click, Ctrl (Cmd) and
Shift click, arrow keys, Enter, Space, Escape, tap and long press.

- Opening a folder enters it. Opening a file downloads it: the vault has no viewer (no previews, ADR-007), and until now
  a click did the same.
- The bar with "Move to…" and "Delete" stands where the person may change the vault. Moving stays inside the vault.
- An entry whose name cannot be read can be selected and deleted, but not opened or moved.
- A refused move or delete stands on its row, as on the Files page.

## Acceptance Criteria
| # | Given / When / Then | Test |
|---|---------------------|------|
| AC-1 | A folder and files / one click on each / only that row is selected, nothing opens or downloads | unit, browser |
| AC-2 | a selected / Ctrl+click c, then Shift+click d / a and c, then c to d are selected | unit, browser |
| AC-3 | A folder, a file, an unreadable entry / double click / the folder opens, the file downloads, nothing happens | unit, browser |
| AC-4 | The list has the focus / arrow keys, Shift+arrow, Enter / the selection moves, grows, the item opens | unit |
| AC-5 | Two items selected / Delete, confirm / both are gone after the ordinary question, not the "Delete vault" one | unit, browser |
| AC-6 | An unreadable entry among the selected / the bar / offers Delete, not Move | unit |
| AC-7 | A vault shared to view / click a row / it is selected, there is no bar | browser code path of the Files page (`editable`) |
| AC-8 | Items selected / another folder of the vault opens / nothing is selected | browser |

## Excluded
A viewer or editor for vault files, the photo grid, downloading only the selected items, and the list of vaults at
`/vaults` (its rows are links, as on "Shared with me").
