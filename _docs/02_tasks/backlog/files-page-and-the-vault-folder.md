---
kind: queue-item
order: 510
source: found while building the web vault page (AZ-3954), batch 239
origin: agent
severity: high
depends_on: [AZ-3954]
status: ready
blocked_on:
created: 2026-12-17
scanned:
---
# The Files page knows the vault folder

## Problem
The Files page of the web app shows the vault as an ordinary folder with unreadable names inside. Someone who tidies up there
can delete the account's only vault without a word about what it is. It stays in the trash for 90 days; until then no new vault
can be made, and the vault page offers to open a vault whose folder is gone and then says "The folder could not be loaded".
The answer of the server for a folder (`NodeView`) does not say that it is a vault.

## Outcome
The vault has its own icon on the Files page and opens the vault page, nothing can be added to it from there, and deleting it
asks first, in words that name the vault. The vault page says that the vault is in the trash and offers to bring it back.

## Code sections
`src/components/11_http_api` (a field of `NodeView`, only with the feature `vault`), `src/web/src/pages/files/`,
`src/web/src/lib/vault/vault.svelte.ts` (state after the folder is gone). The desktop app leaves encrypted names out of the
sync already (batch 239); the phones list no files.

## Acceptance checks
Deleting the vault folder on the Files page shows the warning and needs a second step. After it the vault page says where the
vault is, and after a restore it opens with the same passphrase. A server without the feature sends the same answer as today.

## Needs
A small drawing of the row and the warning, approved by the owner.
