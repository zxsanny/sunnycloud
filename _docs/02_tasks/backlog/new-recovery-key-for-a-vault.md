---
kind: queue-item
order: 520
source: found while building the web vault page (AZ-3954), batch 239
origin: agent
severity: high
depends_on: [AZ-3954]
status: ready
blocked_on:
created: 2026-12-17
scanned:
---
# A new recovery key for a vault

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
