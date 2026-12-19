---
kind: queue-item
order: 540
source: owner request 2026-12-19 ("Build shared vaults now", "One shared passphrase")
origin: owner
severity: high
depends_on: []
status: todo
tracker: AZ-4711
blocked_on:
created: 2026-12-19
scanned:
---
# AZ-4711 Shared vault: share the vault root in place, members reach its files

**Component**: 06 sharing, 02 tree, 03 transfer
**Complexity**: 5 points

## Document Dependencies
- `_docs/02_document/adr/021_shared-vault-with-one-passphrase.md` (the decision), ADR-020 (in-place shares), ADR-007 (vault)

## Problem
A user share refuses any vault node (`06_sharing/src/members.rs:56-60`) and the shared-folder reach query closes at any vault node
(`02_tree/src/shared_repo.rs:17-21`, listings skip them), so a vault cannot be shared.

## Outcome
- 06: the vault root may be shared, as view or edit; a node inside a vault is still refused as a share target.
- 02: through a share of a vault root, the member reaches that vault's nodes and no other vault's; listings include them; an
  editor creates folders, renames, moves inside the same vault and deletes (to the owner's trash); a move across the vault
  boundary stays 409 `vault_boundary`.
- 03: a vault file uploaded through `/api/v1/received-shares/{share_id}/uploads` keeps its `client_meta`, is held to
  `max_vault_file_bytes`, and is charged to the owner.

## Design notes
The reach query closes at any node whose `vault_id` differs from the shared item's own `vault_id` (NULL for an ordinary
share, the vault's id for a shared vault root), instead of at any vault node; listings, `CHANGED_SINCE`, `SAVEABLE` and
`LIVE_TOPS` use the same rule. 06 accepts a node in a vault only when it is the vault root (its parent is outside the vault).

## Acceptance checks
1. Sharing the vault root works; sharing a folder or file inside a vault is refused.
2. A member of a shared vault lists and downloads its files (with `client_meta`); a member of another share does not reach them.
3. A view member cannot write; an edit member can create, rename, move inside, delete; a boundary move is refused.
4. A vault upload over the vault size limit through the share is refused.
5. "Shared with me" (`LIVE_TOPS`, `02_tree/src/shared_repo.rs`) lists a shared vault root.
6. A folder that already has a live user share cannot become a vault root (otherwise the old share would open the new vault
   without the owner choosing to share it); the vault creation is refused until the share ends.
