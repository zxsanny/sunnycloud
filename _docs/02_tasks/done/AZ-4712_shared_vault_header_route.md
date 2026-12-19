---
kind: queue-item
order: 541
source: owner request 2026-12-19 ("Build shared vaults now", "One shared passphrase")
origin: owner
severity: high
depends_on: [AZ-4711]
status: todo
tracker: AZ-4712
blocked_on:
created: 2026-12-19
scanned:
---
# AZ-4712 Shared vault: the member's vault header route and unlock-failure report

**Component**: 20 vault_service, 11 http_api
**Complexity**: 3 points

## Document Dependencies
- `_docs/02_document/adr/021_shared-vault-with-one-passphrase.md` (the decision), ADR-020 (in-place shares), ADR-007 (vault)

## Problem
A member has no way to read the owner's vault header: vault routes are scoped to the caller's account
(`contracts/20_vault_service/vault_http_api.md`, a foreign vault is 404).

## Outcome
- `GET /api/v1/received-shares/{share_id}/vault`: the owner's header, byte-identical, with its ETag, the vault id and the root
  id, when the share's item is a vault root; 404 for any other share or an ended one.
- Replacing the header stays with the owner's own route.
- A member's unlock failure goes to the owner's vault as `vault_failure` with the member as actor.
- OpenAPI and the generated web types follow.

## Acceptance checks
1. A member reads the header byte for byte with the owner's ETag; a stranger and an ended share get 404.
2. A member cannot replace the header.
3. A member's failed unlock writes one audit event on the owner's vault.
