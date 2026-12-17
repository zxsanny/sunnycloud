# Batch Report

**Batch**: 241
**Tasks**: AZ-3675_pipeline_vault
**Date**: 2026-12-17
**Tracker**: In Testing with this commit
**Last cumulative review**: batches 240-241, with this batch

The vault was tested as a whole: the real web page in Chromium and Firefox, the real server with its database and its workers, and
back. It is the last task of the vault.

## What changed

1. **The test** `src/web/tests/e2e/vault-pipeline.spec.ts`, only for a server built with the vault:
   `E2E_API_VARIANT=vault E2E_PLAYWRIGHT_ARGS=vault-pipeline tests/run.sh --profile web`.
2. **A bug it found, fixed** (`src/web/src/lib/vault/vault.svelte.ts`): with the vault open in two tabs of one browser, a passphrase
   changed in one tab left the other with "Something went wrong. Try again.", and trying again never helped. It says now that the
   vault was changed elsewhere, reads the new state, and the next try works.
3. **The control tool of the test server** can exchange the content of two vault files (`vault-swap`) and list what the server has
   of vaults.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3675_pipeline_vault | Done | `src/web/tests/e2e/`, `src/web/src/lib/vault/`, `tests/tools/e2e-ctl/` | 3 tests in 2 browsers, 1 new unit test | None |

## AC Coverage

| AC | Test |
|----|------|
| AC-1, AC-2 | 10 MiB in and out, equal; the server serves neither the content nor the name; no media type, no job; a share is refused with `target_not_shareable` |
| AC-3 | Two exchanged files are both refused and nothing is saved; a browser that gets a header with one changed byte does not open the vault |
| AC-4 | 101 MiB is refused with the limit in words; a change over another browser's change gets 412 |
| AC-5 | The report of a wrong passphrase is in the audit log without secrets; the vault is gone after the account was purged |
| AC-6 | Searched once, below. No standing check was added: the owner wants tests of our own rules only (2026-12-02) |

**AC-6, the callers in the shipped code**: `create_vault`, `get_header`, `replace_header` and `report_unlock_failure` from
`components/11_http_api/src/registry/vault/handlers.rs`; the account hook from `server/src/root/vault.rs`; the vault flag of a folder
from `components/03_transfer/src/upload.rs`; `create_vault`, `unlock`, `unlock_with_recovery`, `begin_encrypt`, `begin_decrypt`,
`rewrap_header` and `lock` from `web/src/lib/vault/engine.ts`.

## Measured by hand, against the same server

| What | Chromium | Firefox | Limit |
|------|----------|---------|-------|
| Opening the vault, 20 times: median, p95 | 0.37 s, 0.90 s | 1.05 s, 1.12 s | 2 s |
| A file of exactly 100 MiB into the vault, and out again | 2.4 s, 2.6 s, equal | 4.5 s, 3.5 s, equal | |

This closes the two open measurements of batch 239 (AZ-3954 AC-2 and AC-4). On the workstation; Safari was not run (no Mac).

## Deliberate breaks

| Break | Outcome |
|-------|---------|
| The page without the fix for two tabs | `says so too when another tab of this browser changed the passphrase` fails |

## Code Review Verdict: PASS

`reviews/batch_241_loop2_review.md`, `cumulative_review_batches_240-241_loop2_report.md`

## Test Suite

On the workstation, 2026-12-17, after `dev` of that day was merged into the branch three times, the last time with editing in shared
folders (`61cdae9`). The last merge changed only the web app: after it the web job, lint, the rule checks and the two-browser test ran
again, the server's checks did not.

- **Green**: 4,483 server tests with the coverage limits, the server built with the vault, with the test clock and with both, the vault
  core natively, in V8 and through Kotlin, the web job (1,244 unit tests, 9 in a real browser, the client equals the server's document),
  lint, layering, dependencies and licences, the checks of the Android app with and without the vault.
- **The secret scan** named four places: the published test values of batch 239 (`src/vault-core/vectors/vault-v1.json`, commit `1eea79f`,
  lines 11, 20, 30) and the same test recovery key in `src/mobile/test/vault_side.dart` (batch 240, commit `46d2fc6`, line 40). None opens
  a real vault. The owner approved their exemption on 2026-12-17, by exact fingerprint in `.gitleaksignore`. The scan is green.
- **Found by this run**: the server test of the tool that prints the API document still expected it without the vault. Batch 239 had
  changed the tool and had not run the server tests. The test has the new rule now.
- **Found by the two-browser test on the merged code**, both when the page is still loading something, both fixed, and both in one test of
  `tests/ui/vault.ui.spec.ts` that fails without the fixes:
  1. A file that reached the page before the vault's folder was open (a drop; the button is disabled then) was lost without a message.
     The page names it as not added now (`refuseFiles`).
  2. The card with the suggested passphrase came when the vault core had loaded and pushed the form 154 px down; a click on "Create the
     vault" in that moment was lost. The card has its place from the start now. The phone has the core built in and no such wait.
     A long suggestion takes a second line (a third on a phone); that room is kept too.
  Before the second fix one of 12 runs of `vault-pipeline.spec.ts` failed in Firefox, after it 30 of 30 passed, and 12 of 12 on the
  final code.
- **The light browser test of the vault** failed once under a load of 67 from other sessions: it carried the 1.2 MB file back as single
  numbers, which took longer than its limit. It compares a checksum now and takes 3.5 s instead of 15 s.
- **Found by reading the merge**: the move dialog of the files page now asks who can see the target folder. On the vault page it would
  always have warned that this could not be checked. It does not ask there, as nothing in a vault can be shared (test in
  `MoveDialog.people.test.ts`).
- 68 server tests are marked as not for every run and were not run. Safari, the iPhone and Swift were not run (no Mac).

## Commit

`[AZ-3675] Vault: the whole way, in two browsers`

## Next Batch: none. The loop closes.
