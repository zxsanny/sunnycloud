# Cumulative Code Review

**Batches**: 268-270 (epic AZ-4697, the user Trash: AZ-4698 listing and restore, AZ-4699 delete forever, AZ-4700 web) | **Date**: 2026-12-19 | **Verdict**: PASS after one fix

## Findings

| # | Severity | Finding | Outcome |
|---|----------|---------|---------|
| 1 | important | The operator restore (`admin restore`, 268's neighbour) did not check the `erased` mark of 269: within minutes of a delete forever, before collection, it could revive the file as a live node still marked erased, which would then never reach the trash again (ADR-008 decision 7: gone for both) | fixed: an erased node is `NotFound` for the operator restore; test `the_operator_cannot_restore_a_file_the_user_erased` |

The batch reviews fixed three more: the listing past the collection due time (268), the vault members cleared by the vault row's removal (269), the vault's delete-forever warning (270).

## Checked across the batches

- **One item rule everywhere**: listing (`PAGE`), restore and erase (`ITEM` + `is_item`) skip erased nodes, nodes deleted with their folder and vault members other than the root; the web shows exactly what the list returns.
- **Restore never meets an erased node**: an erased item is not an item, and what was deleted with it is erased with it; a child deleted earlier on its own keeps its own deletion time, so it is neither revived nor erased with the folder, and its restore goes to `Restored`.
- **The cascade keeps both marks**: it copies the folder's `deleted_at` (268) and `erased` (269), and makes an erased folder's children due at once.
- **Quota**: deleting frees the bytes, the trash shows "use no storage", a restore books them under the ledger's limit, an erase changes nothing (ADR-008 decision 2).
- **The vault end to end**: the Files row deletes the root (two-step warning), the vault page and the Trash restore it with the same ids, delete forever drops every deleted member and then the vault row, and a new vault can be created at once.
- **Routes and gates**: four Session routes, all state-changing ones in the CSRF list and the per-account fakes; OpenAPI and the web types match.

## Left

Nothing open. The v1 limits stay as ADR-008 records them (large folder restores in one transaction; thumbnails and late cascade links until the tombstone purge).
