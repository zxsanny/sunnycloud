# Cumulative Code Review

**Batches**: 271-274 (AZ-4706 a new recovery key, AZ-4708 passphrase tabs, epic of ADR-021 shared vault: AZ-4711 reach,
AZ-4712 header route, AZ-4713 web) | **Date**: 2026-12-19 | **Verdict**: PASS_WITH_WARNINGS

Commits reviewed: f646a555, a6658e92, b2db4fd3, e7d9c25d, 10374b0d (union of their source files; Phases 6 and 7 across
the batches, the batch reviews covered Phases 1 to 5).

## Findings

| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | Low | Spec-Gap | `src/components/20_vault_service/src/service.rs` (`shared_vault`), `src/web/src/lib/vault/vault.svelte.ts` (`loadShared`) | A member is served the header of a vault the owner put in the trash, and the web shows the lock screen |

### Finding Details

**F1: a trashed shared vault opens to a lock screen for a member** (Low / Spec-Gap)
- Location: `shared_vault` matches the owner's vault row by `root_node_id == scope.top()` and does not look at the root's
  state; `vault_repo::find` returns the vault while its root is in the trash (the owner's own page relies on that to show
  "trashed"). `loadShared` sets `phase = 'locked'` without asking for the root's state.
- What happens: the owner deletes the vault (it goes to the trash, the share row stays, ADR-008); a member still gets the
  header, unlocks, and the folder listing then fails, because 02's reach closes at a deleted node. Nothing leaks that the
  member did not already reach: the header is the same bytes they read before, and no file is served.
- Not fixed: neither AZ-4712 nor AZ-4713 says what a member sees while the owner's vault is in the trash, so the expected
  behaviour is a question, not a fix (implement Step 10). Two readings: the member sees "the owner moved this vault to the
  trash" (the share comes back with a restore), or the header route answers 404 like an ended share. Left for
  feature-assess as a `gap-unclear` row.

## Checked across the batches

- **One reach rule, five queries**: `IN_REACH`, `WATCHED_ITEMS`, `CHANGED_SINCE`, `SAVEABLE` and `LIVE_TOPS` all open
  exactly the vault whose root is the shared item (its parent outside every vault) and close at any other vault; a share
  of an ordinary folder still closes at a vault below it, so a vault created under a shared folder stays private.
- **What can be shared**: 06 refuses a node whose parent is in a vault; 20 refuses to make a shared folder a vault, and a
  vault root must be empty, so no share can exist below a new vault. A move across the vault boundary stays 409.
- **One owner of the header**: no member route replaces it (11 registry lists seven vault operations); the web's
  `putNextHeader` path returns `Closed` for a shared vault, and the passphrase and new-recovery-key buttons (271, 274) are
  shown only to the owner. A new recovery key or passphrase change by the owner raises the generation, which a member's
  record then requires (D53 per vault id).
- **Known record keys**: own vault per account (a replaced vault is still noticed), shared vault per account and vault id;
  ADR-021 says "each vault ... by vault id": the own vault keeping the stricter account key is recorded in
  `vault_core_api.md` 4.2.0 and keeps the ADR's goal (the two never refuse each other). No drift that changes a
  consequence.
- **client_meta**: shown to members for vault files only (`for_member`), so the owner's device data of ordinary files
  stays hidden; a member's save into the vault stores the wrapped file key, and transfer checks the vault size limit from
  the saved file's own vault flag.
- **Audit**: a member's failed unlock is one `vault_failure` on the owner's vault with the member as actor, through the
  share opened just before (an ended share is 404 first).
- **Architecture (Phase 7)**: 20 reaches 06 only through the `NodeShares` port in `contracts` (ADR-015); the
  `sunnycloud-sharing` dependency of 20 is a dev-dependency for tests; the server root wires `PgShareGuard`. No new cycle,
  no import of a non-public file, ADR-020 and ADR-021 followed (vault format and core unchanged).

## Left

F1, for feature-assess. ADR-021's own limits stay as it records them (one passphrase for everyone, no key rotation for a
removed member; the old recovery key still opens a header copy on a device that never saw the new one, OPERATOR_TODO N20).
