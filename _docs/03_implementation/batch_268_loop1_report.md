# Batch 268 (loop 1): Trash listing and whole-folder restore

**Task**: AZ-4698 (epic AZ-4697, ADR-008) · **Date**: 2026-12-18

## Done
- `contracts::TreeTrash` (`list_trash`, `restore_from_trash`) with `TrashItem`, `TrashPage`, `TrashRestored`, `TrashError`.
- 02: `PgTreeRestore` implements it (`trash.rs`, `trash_repo.rs`); the cascade copies the folder's `deleted_at` to what it
  marks; a file is listed only while its blob waits in `blob_gc`, until its due time.
- 11: `GET /api/v1/trash-items`, `POST /api/v1/trash-items/{id}/restorations` (Session); `TrashError` mapping (404, 422
  `invalid_cursor`, 507 `quota_exceeded`); security matrices (CSRF, IDOR) cover both.
- Server wiring (`api.rs`); `retention` default 30 days; OpenAPI and web types regenerated.
- Docs: ADR-008 consequences, 02 and 11 contracts, 02 description, config helper, system flows.

## Checks
- `cargo test -p sunnycloud-tree` 166 passed (5 new trash tests on the real database, registry, ledger and cascade).
- `cargo test -p sunnycloud-http-api -p sunnycloud-server -p sc_config`: all suites pass.
- rust-lint OK, check-db-gates 6/6, rustfmt on the changed files, openapi-drift equal.

## AC coverage
- AC-90: listing (newest first, contents of a deleted folder not listed, quota unchanged by trash): tests 1, 5.
- AC-91: whole restore, same ids, conflict-copy name, `Restored`, over-quota refusal: tests 1 to 4.
