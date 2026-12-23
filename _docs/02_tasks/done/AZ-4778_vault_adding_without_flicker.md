---
loop: 31
branch: loop/31-vault-upload-progress
---
# Adding files to a vault does not flicker and shows one steady progress

**Task**: AZ-4778_vault_adding_without_flicker
**Complexity**: 3 points
**Dependencies**: AZ-4759, AZ-4761
**Component**: 16 web_app
**Tracker**: AZ-4778
**Epic**: AZ-4473

## Problem
Owner, 2026-12-23: "Uploading files is very flickering. Should not flicker and show in the bottom right corner the progress".
Each finished file brings a row whose sealed name is not open yet, and `OpenVault.svelte` showed the loading placeholder
instead of the whole list until it was. The panel had a row per file, so its height changed with every file.

## Acceptance Criteria
| # | Given / When / Then | Test |
|---|---------------------|------|
| AC-1 | An open folder / 25 files are added / the list never leaves the screen | browser |
| AC-2 | The same / the panel at the bottom right / one row, one bar, "n of m added", one height | unit, browser |
| AC-3 | Some files are refused / the panel / they are not counted, each has its message below, "Clear messages" removes all | unit |
| AC-4 | Files are being added / Cancel / nothing more gets in, also not the file being encrypted | unit |
| AC-5 | A folder is reloaded or a row renamed / the old rows stay until the new ones can be shown | code path of AC-1 |

## Found on the way
An empty file could not be added to a vault ("changed or damaged"): the format's one empty last chunk was not written.
Fixed in `engine.ts`, with a test.
