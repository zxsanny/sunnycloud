---
kind: queue-item
order: 542
source: owner request 2026-12-19 ("Build shared vaults now", "One shared passphrase")
origin: owner
severity: high
depends_on: [AZ-4711, AZ-4712]
status: todo
tracker: AZ-4713
blocked_on:
created: 2026-12-19
scanned:
---
# AZ-4713 Shared vault: web, share the vault and open a vault shared with you

**Component**: 16 web_app
**Complexity**: 5 points

## Document Dependencies
- `_docs/02_document/adr/021_shared-vault-with-one-passphrase.md` (the decision), ADR-020 (in-place shares), ADR-007 (vault)

## Problem
The web loads only the account's own vault (`src/web/src/lib/vault/vault.svelte.ts:46-62`) and remembers one vault per account
(`src/web/src/lib/vault/known.ts:6`).

## Outcome
- Owner: the share dialog offers the vault root with the warning "people you share it with open it with your passphrase and can
  keep what they open"; ending a share offers a passphrase change.
- Member: "Shared with me" shows the vault; it opens with the owner's passphrase or recovery key; view lists, downloads and
  decrypts names; edit also uploads, creates folders, renames, moves and deletes; a member gets no passphrase change and no new
  recovery key.
- The known-vault record is kept per vault id, so a member's own vault and a shared one do not refuse each other.

## Acceptance checks
1. An owner shares the vault; the member opens it with the passphrase and sees the decrypted names.
2. A view member has no upload or delete; an edit member uploads a file the owner then opens.
3. Opening a shared vault does not disturb the member's own vault record, and the reverse.

## Found while building AZ-4711 (resolved in AZ-4713)
- Vault creation answers 409 `vault_exists` also when the folder is shared (ADR-021, check 6 of AZ-4711). The vault
  dialog names all three causes: the account already has a vault, the folder is not empty, or the folder is shared (end
  the share first).

Resolved: the web makes a vault only on a folder it has just created (empty, unshared), so `vault_exists` there can only
mean "the account already has a vault"; the dialog's present handling (read the vault again) stays.
