# Batch Report

**Batch**: 235
**Tasks**: AZ-4013_vault_wasm_adapter, AZ-4014_vault_uniffi_adapter
**Date**: 2026-12-16
**Tracker**: AZ-4013 and AZ-4014 In Testing with this commit
**Last cumulative review**: batches 231-233 (next after batch 236)

The browser and the phones can now use the vault core. Both get the same calls, and a device remembers which vault it
opened, so a server cannot replace the vault by another one without the person noticing (owner decision D53, option A,
2026-12-16).

## What changed

1. **A device remembers its vault.** After an unlock the app keeps 56 bytes of public data (`KnownVault`). The next unlock
   refuses another vault (`NotTheKnownVault`) and an older state of the same one (`HeaderRolledBack`), before it spends time
   on the passphrase.
2. **The interface for the browser** (`src/vault-core/src/web.rs`). Random bytes come from the page and are used once; the
   module itself cannot ask for any. Errors arrive in JavaScript with their name and fields.
3. **The interface for Android and iOS** (`src/vault-core/src/phone.rs`). Random bytes come from the system inside the
   library. Bindings are generated for Kotlin and Swift.
4. **Locking reaches everything** (`src/vault-core/src/session.rs`): one `lock` wipes the vault key and the keys of all files
   still open, however many references the app holds.
5. **The web app's build makes the vault module** (`src/web/scripts/build-wasm.sh`, the web stage of the server image, the
   licence notices). Nothing loads it until the vault page exists. ESLint refuses `Math.random` in `src/web/src/lib/vault/`.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4013_vault_wasm_adapter | Done | `src/vault-core/src/{web,session,known,unlock,create,header,file,name,error,lib,constants}.rs`, `Cargo.toml`, `ci/vault-core-ci.sh`; `src/web/{scripts/build-wasm.sh,eslint.config.js,tsconfig.json,vite.config.ts,src/lib/vault/random.ts}`; `deploy/docker/api.Dockerfile`, `.dockerignore` | `web/tests.rs` (4), `session/tests.rs` (3), `tests/lint-rules.test.ts` (1 new), the crate's 85 other tests in V8 | Safari `NOT-RUN(H-MAC)` |
| AZ-4014_vault_uniffi_adapter | Done | `src/vault-core/src/phone.rs`, `tests/uniffi/swift/main.swift` | `tests/uniffi/kotlin/Vault.kt` | Swift `NOT-RUN(H-MAC)` |

## AC Coverage

| AC | Test |
|----|------|
| AZ-4013 AC-1 | All tests of the crate run in V8 and pass as natively; `web::tests::a_vault_works_through_the_exports`, `errors_arrive_as_named_errors_with_their_fields`. Chromium and WebKit: the record `spikes/AZ-4013_vault_in_a_worker.md` |
| AZ-4013 AC-2 | `web::tests::random_bytes_are_used_once`; `vault-core-ci.sh wasm` step 4 (the module asks JavaScript for no random bytes); `tests/lint-rules.test.ts` (`Math.random` is refused, with a seeded call) |
| AZ-4013 AC-3, AC-4 | The record: 100 MiB in Chromium and WebKit under the site's policy, 0 violations, module memory 69.6 MiB before and after. Safari: `NOT-RUN(H-MAC)` |
| AZ-4013 AC-5 | `session::tests::locking_closes_every_handle_of_the_vault_and_of_its_files`; the record, "What the page must do" |
| AZ-4013 AC-6 | `web::tests::a_header_may_ask_for_128_mib_and_no_more` |
| AZ-4014 AC-1 | `vault-core-ci.sh uniffi`; `scripts/ci/mobile-check-no-vault.sh` (no release links the crate) |
| AZ-4014 AC-2, AC-3, AC-5 | `tests/uniffi/kotlin/Vault.kt` on a JVM |
| AZ-4014 AC-4 | `NOT-RUN(H-MAC)`: `tests/uniffi/swift/main.swift` is written and has never run |
| D53 | `create::tests::rewrap::a_device_opens_the_header_it_knows_or_a_newer_one`, `another_vault_and_a_second_header_of_the_same_age_are_refused_before_the_derivation`, `a_change_needs_the_newest_genuine_header_of_the_same_vault` |

**Deliberate breaks:** 6, each caught: no comparison with the known vault; a second header of the same age accepted; `lock`
keeps the open files; the page's random bytes not wiped; a used array accepted; the desktop's memory cap in the browser.

## Code Review Verdict: PASS

`reviews/batch_235_loop2_review.md`

## Test Suite

- `vault-core`: natively, in V8, through its Kotlin bindings, its licence list, the `mobile-core` bindings: green.
- Lint, formatting, layering: green. Web: ESLint, type check, 1,149 unit tests: green.
- The rest of the workspace does not use the crate and has not changed; the full run follows with batch 236.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The module is 1.1 MB with gzip, of which 0.9 MB is the strength check for a new passphrase | 19 description, risk 5 | One module is kept; only the vault page loads it. The numbers are in the record | clear |
| 2 | The page needs the server's limit for a vault file, and the server does not publish it | AZ-3954 AC-4 | `max_vault_file_bytes` in the server information, with AZ-4662 | clear |

## Commit

`[AZ-4013] [AZ-4014] Vault: interfaces for the browser and the phones`

## Next Batch: AZ-4662_vault_entries_must_be_sealed
