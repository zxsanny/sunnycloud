# Batch 269 (loop 1): Delete forever and empty the trash

**Task**: AZ-4699 (epic AZ-4697, ADR-008 decision 5) · **Date**: 2026-12-18

## Done
- Migration `20261218130000_add_nodes_erased`: `nodes.erased boolean NOT NULL DEFAULT false`.
- 02 `erase.rs`: `erase_from_trash` (one transaction under the account lock: item and what was deleted with it, and
  for a vault root every deleted vault member; queued blobs `Due::Now`; `erased` mark; every `ErasedNodesHook`);
  `empty_trash` page by page. Listing and item lookup skip erased nodes; the cascade copies `erased` and makes an
  erased folder's children due at once.
- `contracts::ErasedNodesHook`, implemented by 06 `PgShareLifecycle` (member shares and links) and 20
  `PgVaultLifecycle` (the vault row); wired in the server (vault hook only with feature `vault`).
- 11: `DELETE /api/v1/trash-items/{id}` (204), `DELETE /api/v1/trash-items` (200 `{erased}`); matrices and CSRF list.
- OpenAPI and web types regenerated; docs: ADR-008, 02 and 11 contracts, 02, 06 and 20 descriptions.

## Checks
- Tree 197 passed (5 new erase tests, real database, queue, cascade and vault service); http-api, server (with and
  without `vault`), sharing, vault-service, contracts: 924 passed.
- rust-lint OK, check-db-gates 6/6, check-migrations OK (up, down, up), openapi-drift equal.

## AC coverage
- AC-92 (delete forever: gone from the trash, content due at once, shares end, a vault frees its slot): tests 1 to 5.
