---
kind: queue-item
order: 520
source: found while building the web vault page (AZ-3954), batch 239
origin: agent
severity: high
depends_on: [AZ-3954]
status: done
tracker: AZ-4706
blocked_on:
created: 2026-12-17
scanned:
---
# AZ-4706 A new recovery key for a vault

## Problem
The recovery key is shown once, when the vault is made. Whoever closes the page before writing it down, or loses the paper, or
thinks that someone saw it, cannot get another one, and a key that someone saw keeps opening the vault for ever. The only way
today is a new vault and moving every file by hand.

## Outcome
On the vault page, an open vault offers "Make a new recovery key". It asks for the passphrase, shows the new key once, and the
old one no longer opens the vault.

## Code sections
`src/vault-core` (a header with a new recovery wrapping, like the passphrase change in `rewrap_header`, with its vectors and
the counter that refuses older headers), `contracts/19_vault_core/`, `src/sync-core-wasm`, `src/web/src/pages/vault/`.

## Acceptance checks
After the change the new key opens the vault and the old one does not; the passphrase and every file still work; a copy of the
old header is refused on a device that has seen the new one.

## Needs
Goes before or into the outside security review (OPERATOR_TODO N20), because it changes the vault core.

## As built (batch 271)
- `vault_core::new_recovery_key` (`src/vault-core/src/create.rs`): checks the header like `rewrap_header`, then that the present
  passphrase opens it to the open vault's key (constant-time compare); generation + 1, a new random recovery key and recovery
  wrap; salt, costs and passphrase wrap kept. Random order: recovery key 32, nonce 24. WASM: `OpenVault.new_recovery_key`.
- Web: "Make a new recovery key" on the open vault page (`NewRecoveryKey.svelte`), store `newRecoveryKey` (phase `recovery`,
  the existing save-your-key screen); the header put with `If-Match` is shared with the passphrase change (`lib/vault/header.ts`).
- Not done here: a vector in `vectors/vault-v1.json` (the unit tests pin the behaviour; the format bytes did not change), the
  phone (UniFFI) export, which comes with the iOS vault. Known limit: the old key still opens an old header copy on a device
  that never saw the new one; for the outside security review (N20).
