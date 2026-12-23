# Feature assessment — loop 27

loop: 27
feature: files-context-menu
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-23
**Verdict**: COMPLETE — 14 covered / 6 out-of-scope / 0 gap-clear / 0 gap-unclear

Tests: M = `src/web/src/pages/FilesPage.menu.test.ts`, Z = `lib/transfer/service.zip.test.ts` and `zip.test.ts`, P = `pages/files/ShareDialog.several.test.ts`, N = `pages/files/newItem.test.ts`, B = `src/web/tests/ui/menu.ui.spec.ts`, S = `smoke27.mjs`.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S1 | A right click on one entry: Open, Share, Download | covered | M, B, S; `ContextMenu.svelte` |
| S2 | Several selected: Share and Download act on all of them | covered | M, P, Z, B, S |
| S3 | A right click outside the selection is about the clicked entry | covered | M, S; `browse.ts` |
| S4 | The menu key and Shift+F10 | covered | M, B, S |
| S5 | A folder, or files and folders, as one zip | covered | Z, B, S; `zipEngine.ts` |
| S6 | A file that fails its check, is refused or offline | covered | Z; left out and named |
| S7 | Cancel, a lost connection, a browser without a save dialog | covered | Z |
| S8 | A vault among the items | covered | M; Share and Download are off |
| S9 | Sharing several: a member of only some, a refused item | covered | P |
| S10 | A received share | covered | M, S; no Share |
| S11 | The empty space makes a document or a folder (owner, during the loop) | covered | M, B, S; `NewItems.svelte` |
| D1 | A taken name | covered | M, S; refused in the dialog |
| D2 | An empty folder, and a page shorter than the window | covered | S; the area fills the page |
| D3 | A folder one may only view | covered | M, S; the browser's menu stays |
| O1 | Editing Word and Excel files in the app | out-of-scope | loop 23 |
| O2 | The same menus in an open vault and on the Vaults page | out-of-scope | spec |
| O3 | The menu on the "Shared with me" list | out-of-scope | spec |
| O4 | An entry's menu on a touch screen: a long press selects | out-of-scope | spec |
| O5 | One link for several files | out-of-scope | spec |
| O6 | Rename, Move and Delete in the menu | out-of-scope | not asked; in the row menu and the selection bar |

### Not walked
none
