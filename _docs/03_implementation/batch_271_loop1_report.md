# Batch 271 (loop 1): A new recovery key for a vault

**Task**: AZ-4706 (backlog item new-recovery-key-for-a-vault) · **Date**: 2026-12-19

## Done
- vault-core `new_recovery_key`: the header is checked as in a passphrase change, then the present passphrase must
  open it to the open vault's key (constant-time compare); generation + 1, a new random recovery key and recovery
  wrap, every other field kept. WASM export `OpenVault.new_recovery_key` (`RenewedRecovery`).
- Web: "Make a new recovery key" on the open vault page (`NewRecoveryKey.svelte`); the new key on the existing
  save-your-key screen, with a line that the old key no longer opens the vault; the header put with `If-Match`
  shared with the passphrase change (`lib/vault/header.ts`); vault types moved to `lib/vault/types.ts` (file length).
- Docs: vault_core_api 4.1.0, vault_format 2.4.0 (random byte order), 19 and 16 descriptions.

## Checks
- vault-core: 94 unit tests + doc and integration tests passed (4 new); clippy `-D warnings` with no features,
  `passphrase-policy`, all features, and the wasm32 `wasm` build; rustfmt clean.
- Web: typecheck 0 errors, lint clean, 104 files / 1278 tests passed (3 new), build with `WEB_VAULT_PAGE=1`.

## AC coverage
- New key opens, old does not, passphrase and vault key unchanged: `recovery_key.rs` (core), vault.test.ts (store).
- A device that saw the new header refuses the old one with either key: `recovery_key.rs`, vault.test.ts.
- Wrong passphrase or an older header changes nothing: `recovery_key.rs`, vault.test.ts.

## Not done / deviation
- No vector in `vectors/vault-v1.json` and no phone (UniFFI) export: both come with the iOS vault.
- Known limit: the old key still opens an old header copy on a device that never saw the new one. For the outside
  security review (OPERATOR_TODO N20).
