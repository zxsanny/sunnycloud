# Batch Report

**Batch**: 274 (loop 1, `dev`)
**Tasks**: AZ-4713_shared_vault_web
**Date**: 2026-12-19
**Tracker**: AZ-4713 → In Testing (after the commit)
**Last cumulative review**: `cumulative_review_batches_268-270_loop1_report.md` (batches 271–274 since)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4713_shared_vault_web | Done | 20 web source, 3 web test files, 1 contract doc | 4 new vault store, 2 new page tests; web 1287/1287 | None open |

What changed (ADR-021):
- Owner: the vault row's menu has "Share…"; the share dialog says that people open the vault with the owner's passphrase and
  can keep what they open, and that a vault has no links. Removing someone offers a passphrase change.
- Member: a shared vault in "Shared with me" opens at `/shared/:share/vault`; the lock screen names the owner and asks for
  their passphrase or recovery key. Names, downloads and (with edit access) uploads, new folders, renames, moves and
  deletes go through the share. A member has no passphrase change and no new recovery key; a failed unlock is reported on
  the share. An ended share says so.
- The known-vault record of a shared vault is kept per vault id; the own vault's record keeps the D53 rule (per account).
  Recorded in `vault_core_api.md` 4.2.0.

AC coverage:

| AC | Test |
|----|------|
| 1 member opens with the passphrase and sees decrypted names | `vault.shared.test.ts` › opens for a member with the owner passphrase, decrypts names and files…; `FilesPage.vault.test.ts` › shares the vault with the warning…; `SharedWithMe.test.ts` › opens a shared vault on the vault page and can leave it |
| 2 viewer no upload/delete; editor uploads, owner opens it | `vault.shared.test.ts` › uploads through the share for an editor…; viewer: `sharedBy.canEdit` false (first test), buttons and row menu gated on it in `OpenVault.svelte` / `VaultRowActions.svelte` |
| 3 own and shared records do not disturb each other | `vault.shared.test.ts` › keeps the member own vault record and the shared one apart, both ways |

## Code Review Verdict: PASS_WITH_WARNINGS

Three findings: an own-vault load could finish after a switch to a shared vault (fixed: each await checks the share);
a view-only drop showed the wrong refusal (fixed: ignored); the member's role is read once per load (skipped: the server
refuses what the role does not allow).

## Test Suite

Web only: typecheck, lint (eslint, prettier) and vitest PASS (106 files, 1287 tests). No server source changed.

## Discovered during implementation

| Spec ref | What | Proposed handling | Clarity |
|----------|------|-------------------|---------|
| AZ-4713 note from AZ-4711 (`vault_exists` causes) | The web makes a vault only on a folder it has just created, so only "already has a vault" can occur. | No dialog change; note closed in the task. | clear |
| Outcome "known-vault record per vault id" vs D53 ("never under an id the server named") | Applied per vault id to shared vaults only; the own vault keeps the D53 key so a replaced vault is still noticed. | Documented in `vault_core_api.md` 4.2.0. | clear |
