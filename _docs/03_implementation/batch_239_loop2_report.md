# Batch Report

**Batch**: 239
**Tasks**: AZ-3954_web_vault_page
**Date**: 2026-12-17
**Tracker**: In Testing with this commit
**Last cumulative review**: batches 237-239, with this batch

The web app of v1.2 has the vault page: make a vault, open it with the passphrase or the recovery key, add, save, rename, move and
delete files, change the passphrase, lock. The owner approved its screens on 2026-12-17.

## What changed

1. **The page** (`src/web/src/pages/VaultPageV12.svelte`, `pages/vault/`) and what is behind it (`src/web/src/lib/vault/`). The
   keys live in a Worker of their own, which ends when the vault is locked. No rule of the vault is copied into the page: the
   reasons come from the vault core.
2. **Uploads of sealed files** go through the same transfer service as every other file (`uploadSealed`,
   `contracts/16_web_app/transfer_service.md` 1.3.0): same queue, same progress, same retries.
3. **The build flag** `WEB_VAULT_PAGE=1` adds the page. The server image sets it only when it is built with the feature `vault`.
   An app of v1.0 or v1.1 has none of this code.
4. **The desktop app** leaves encrypted names out of the sync, so nobody gets a folder of unreadable files on their computer. This
   was the open point of the last cumulative review.
5. **Size limit**: the page says "100 MB", as the owner approved, and refuses a larger file before anything is sent.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3954_web_vault_page | Done; three measurements open (below) | `src/web/**`, `src/sync-core-wasm/**`, `src/desktop/daemon/src/local_changes/rules.rs`, `src/components/11_http_api/src/bin/openapi_diff.rs`, `deploy/docker/api.Dockerfile` | 13 new unit tests, 1 in a real browser, 1 for the desktop rule | See "Discovered" |

## AC Coverage

| AC | Test |
|----|------|
| AC-1 to AC-7, AC-9, AC-12, AC-13 | `src/web/src/lib/vault/vault.test.ts`, with the real vault core |
| AC-3, AC-7, AC-8, AC-9 again, in Chromium with the page rules of the release | `tests/ui/vault.ui.spec.ts`: the memory of the page is searched after the lock, the browser's storage is read, every request is recorded |
| AC-11 | The row menu says why there is no link; the server's refusal is in the tests of the sharing component |
| AC-2, the time (at most 2 s) and AC-4, a file of exactly 100 MiB in the browser | Not measured yet: with AZ-3675, against the real server |
| AC-10, memory on an iPhone and on a 4 GB Android phone | Not measured: needs the owner's phones (`OPERATOR_TODO.md` N17, N18) |

## Deliberate breaks

| Break | Outcome |
|-------|---------|
| The page as it was before the review, with the 2 tests for a lost answer and a lock during the creation | both tests fail |

## Code Review Verdict: PASS

`reviews/batch_239_loop2_review.md`, `cumulative_review_batches_237-239_loop2_report.md`

## Test Suite

On the workstation, 2026-12-17. **Green**: lint, layering, dependencies and licences, the script tests, the whole web job (1,162 unit
tests, 8 in a real browser, the generated client equals the server's document).

**Red**: the secret scan. It names three values in `src/vault-core/vectors/vault-v1.json`, committed and pushed with batch 236
(`1eea79f`). They are the published test keys of the vectors: made from the bytes 00 01 02 … and opening nothing but the vectors.
The scan reads the whole history, so it stays red on `dev` after the merge until these values are exempted. The last exemption of
this scan was approved by the owner (2026-12-03), so this one is asked too. Nothing in this batch is named by the scan.

## Discovered during implementation

- The Files page shows the vault as an ordinary folder, and deleting it there deletes the account's only vault without a warning:
  `backlog/files-page-and-the-vault-folder.md`.
- Nobody can make a new recovery key for a vault: `backlog/new-recovery-key-for-a-vault.md`.
- The vault on the iPhone has no task: `backlog/ios-vault.md`.

## Commit

`[AZ-3954] Vault: the web page`

## Next Batch: AZ-4027_mobile_vault_screen
