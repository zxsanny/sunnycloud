# Feature assessment — loop 31

loop: 31
feature: vault-upload-progress and vault-long-names
rounds: 1
verdict: COMPLETE
report_of_round: 1

## Round 1

**Date**: 2026-12-23
**Verdict**: COMPLETE — 13 covered / 4 out-of-scope / 0 gap-clear / 0 gap-unclear

Tests: V = `src/web/src/lib/vault/vault.test.ts`, A = `lib/vault/adding.test.ts`, J = `pages/vault/VaultJobs.test.ts`, B = `src/web/tests/ui/vault.ui.spec.ts`, Z = `lib/transfer/zip.test.ts`, C = `src/vault-core/src/name/tests.rs`, T = `src/components/02_tree/tests/tree/`, S = `smoke31.mjs`.

| id | scenario | status | evidence |
|----|----------|--------|----------|
| S1 | The list does not flicker while many files are added | covered | V, B, S; `vault.svelte.ts` |
| S2 | One steady progress at the bottom right | covered | J, B, S; `VaultJobs.svelte` |
| S3 | A refused, failed or cancelled file among others | covered | V, A, J; `adding.svelte.ts` |
| S4 | An empty file | covered | V |
| S5 | 256 letters: Ukrainian, emoji, typed in pieces; 257 refused | covered | C, S; `name.rs` |
| S6 | Names sealed before the change, and their conflict copies | covered | C, `vectors.rs` |
| S7 | Conflict copies of a long name, and copies of copies | covered | C, `shared/names/tests/conflict.rs` |
| S8 | The long form outside a vault | covered | T `vault_plain_entries.rs`, `constraints.rs`, S |
| S9 | Saving a long name to a disk, alone and in a zip | covered | Z, S; `zipNames.ts` |
| D1 | A name that turns into `..` when it is cut (review) | covered | Z |
| D2 | The operator restores a vault file by its path (review) | covered | T `vault_plain_entries.rs`; `split_stored_path` |
| D3 | An old web client that still writes short names | covered | T, `sealed_name_v1` |
| D4 | The desktop app meets a long name | covered | `local_changes/tests/rules.rs` |
| O1 | Names above 255 bytes for ordinary files and the vault's own folder | out-of-scope | spec, D73 |
| O2 | An installed phone app reads new names only after an update | out-of-scope | D73: accepted by the owner; release order recorded |
| O3 | The phone's save dialog with a very long name | out-of-scope | spec: left to Android, not tried on a device |
| O4 | Vaults on the desktop | out-of-scope | spec: left out as before |

### Not walked
none
