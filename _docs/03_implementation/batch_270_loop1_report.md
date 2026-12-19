# Batch 270 (loop 1): Web Trash page, vault row and vault restore

**Task**: AZ-4700 (epic AZ-4697, ADR-008 decision 6) · **Date**: 2026-12-19

## Done
- API client: `getTrashItems`, `postTrashRestoration`, `deleteTrashItem`, `deleteTrashItems`; store `$lib/trash`.
- `/trash` page and nav item: list, Show more, Restore with a link to where the item is, Delete forever (second
  click, vault warning), Empty trash.
- Files page vault row (drawing approved 2026-12-18): lock icon, "Encrypted. Opens on the Vault page", opens
  `/vault`, menu Open vault / Delete, two-step warning with a tick box (row menu and selection bar); no move into or
  of the vault from Files.
- Vault page: phase `trashed` with "Restore vault".
- The node answer's `vault` flag came with batch 19da8f62.

## Checks
- `bun run typecheck` 0 errors, `bun run lint` clean, `bun run test` 104 files / 1275 tests passed (14 new),
  `bun run build` with and without `WEB_VAULT_PAGE`.

## AC coverage
- AC-90 to AC-93 on the web: TrashPage.test.ts (list, restore, refusal, delete forever, empty, vault warning),
  FilesPage.vault.test.ts (row, menu, two-step delete), vault.test.ts (trashed phase, restore, folder-above case),
  trash.test.ts (paging, drop on restore and erase, empty).

## Deviation
- The approved drawing named a number of days in the warning; the text names none, since the retention is a server
  setting (30 days by default since ADR-008).
