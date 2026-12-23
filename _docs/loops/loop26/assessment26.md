# Feature assessment — loop 26

loop: 26
feature: vault-like-folder
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-23
**Verdict**: COMPLETE — 11 covered / 4 out-of-scope / 0 gap-clear / 0 gap-unclear

Tests: U = `src/web/src/pages/vault/VaultFileList.test.ts`, B = `src/web/tests/ui/vault.ui.spec.ts` (AZ-4761), S = `smoke26.mjs`.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S1 | A click selects and opens nothing | covered | AC-1; U, B, S; `VaultFileList.svelte`, `browse.ts` |
| S2 | Ctrl and Shift clicks | covered | AC-2; U, B, S; `selection.svelte.ts` |
| S3 | A double click on a folder, a file, an unreadable entry | covered | AC-3; U, B, S; `OpenVault.svelte` `open` |
| S4 | Keyboard; Enter held down downloads once | covered | AC-4; U, S; `browse.ts` |
| S5 | Several items are moved or deleted | covered | AC-5; U, B, S; `SelectionBar.svelte` |
| S6 | An unreadable name among the selected | covered | AC-6; U; `movable` in `OpenVault.svelte` |
| S7 | A vault shared to view | covered | AC-7; S; `editable` in `OpenVault.svelte` |
| S8 | Another folder opens | covered | AC-8; B, S; `selection.reset` in `OpenVault.svelte` |
| D1 | The server marks everything in a vault as `vault`: the bar would ask to delete "the vault" | covered | AC-5; U; `mover` in `SelectionBar.svelte` |
| D2 | A refused move was shown nowhere in the vault | covered | U; the row shows `rowRefusals` |
| D3 | A tap on a phone | covered | S; `browse.ts` |
| O1 | A viewer or editor for vault files | out-of-scope | spec, Excluded |
| O2 | The photo grid | out-of-scope | spec, Excluded |
| O3 | Downloading only the selected items | out-of-scope | spec, Excluded |
| O4 | Click selection in the list of vaults | out-of-scope | spec, Excluded |

### Not walked
none
