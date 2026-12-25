# Feature assessment — loop 40

loop: 40
feature: grid-folders-first-across-pages
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-24
**Implement pass**: one batch, in the working tree on `8e6b32e5`
**Verdict**: COMPLETE — 8 covered / 1 out-of-scope / 0 gap-clear / 0 gap-unclear

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S1 | A folder that sorts after 1,000 files is among the tiles before scrolling, and scrolling adds none | covered | AC-1; `filesLayout.ui.spec.ts`, `FilesPage.test.ts`; `folder.svelte.ts` `loadFolders` |
| S2 | The same through a share, vaults left out | covered | AC-2; `shared_scope.rs`, `sharing/received.rs`; `SHARED_FOLDERS_PAGE`. The web page and store are the same code for both |
| S3 | `kind=folder` pages like the listing; another `kind` is refused | covered | AC-3; `reader_listing.rs`, `datapath/tree.rs`; `only_folders` |
| S4 | A folder beyond the page is created, renamed, deleted or moved by another device | covered | AC-4; `folder.ahead.test.ts`; `place`, `remove` |
| S5 | A page brings an older row of a folder renamed meanwhile | covered | AC-4; `folder.ahead.test.ts`; `loadMore` |
| S6 | The folders cannot be read | covered | AC-5; `folder.ahead.test.ts`; `foldersAfter` |
| S7 | Another folder is opened, or the list is reloaded, while the folders are read | covered | AC-4; `folder.ahead.test.ts`; `loadFolders` |
| S8 | A small folder makes no extra request | covered | `folder.ahead.test.ts`; `foldersMissing` |
| S9 | The list view keeps its order by name | out-of-scope | decision D3 |

### Not walked

- none
