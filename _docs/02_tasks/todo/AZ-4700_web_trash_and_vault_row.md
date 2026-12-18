# Web Trash page, vault row and vault restore

**Task**: AZ-4700_web_trash_and_vault_row
**Name**: Web Trash and vault row
**Description**: The web app gets a Trash page; the Files page shows the vault as a vault and warns before deleting it; the vault page offers to restore a vault in the trash
**Complexity**: 5 points
**Dependencies**: AZ-4698_trash_listing_and_folder_restore, AZ-4699_trash_delete_forever; after the loop-3 worktree (Files page) is merged
**Component**: web, 11 HTTP API (vault member on the node answer)
**Tracker**: AZ-4700
**Epic**: AZ-4697 (E-35)

**Owns**: AC-90 to AC-93 on the web. Absorbs backlog item `files-page-and-the-vault-folder` (drawing approved by the owner
2026-12-18: lock-icon row "Encrypted. Opens on the Vault page", two-step warning "Delete your vault?" with a tick box,
vault page "Your vault is in the trash" with "Restore vault").

## Outcome
- Node answers carry `vault: true` for a vault root and its content (only then; a server without vaults answers as before).
- Files page: the vault row opens the vault page; no upload, new folder, rename, move or share into it from Files; delete
  (single or among ticked rows) shows the vault warning.
- Trash page: list, restore, delete forever, empty trash; a restored item appears where it came back.
- Vault page: a vault in the trash shows the restore offer.
