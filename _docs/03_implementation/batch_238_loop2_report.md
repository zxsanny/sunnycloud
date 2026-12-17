# Batch Report

**Batch**: 238
**Tasks**: AZ-4025_mobile_vault_core_library, AZ-4026_mobile_vault_operations
**Date**: 2026-12-16
**Tracker**: both tasks In Testing with this commit
**Last cumulative review**: batches 234-236

The Android app of v1.2 can now make, open and use a vault: everything except its screen. Two phones share a vault through the
real server in a test. The screen (AZ-4027) is drawn and waits for the owner's approval.

## What changed

1. **The crate `mobile_vault`** (`src/mobile_vault/`): make a vault, open it with the passphrase or the recovery key, list, add,
   save, rename, delete, lock. It joins the vault core with the app's own sign-in and transfers. The interface is in
   `contracts/17_android_app/phone_vault.md`.
2. **One library per app, two apps.** v1.2 is built from `mobile_vault`, v1.0 and v1.1 from `mobile_backup`, which does not
   depend on the vault core. `MOBILE_VAULT=1` chooses. This answers the open question of `module-layout.md` (exception 6).
3. **Checks**: the interface for Kotlin must match the Rust source, the Kotlin of the backup must be the same in both libraries,
   and an app with the vault is refused as v1.0 and the other way round.
4. **CI**: the job `mobile-vault` builds the v1.2 library and release app beside the job `mobile`, which is not the longest one,
   so a run takes no longer.
5. Small openings for the above: `BackupCore::signed_in` (Rust only), `request_path` of sync-core, the feature `session` of the
   vault core.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4025_mobile_vault_core_library | Done | `scripts/ci/mobile-*.sh`, `layering.py`, `rust-lint.sh`, `ci.yml`, `android/app/{build.gradle.kts,src/vault,src/androidTestVault}` | 2 on the emulator | The emulator test is not in CI (below) |
| AZ-4026_mobile_vault_operations | Done; two checks need the owner's phone | `src/mobile_vault/**`, `src/mobile_backup/src/{api,backup_core,lib}.rs`, `src/sync-core/src/**`, `src/vault-core/src/{lib,session}.rs`, `server/tests/vault_phone/` | 14 in the crate, 1 on the real server | None |

## AC Coverage

| AC | Test |
|----|------|
| AZ-4025 AC-1, AC-4 | `mobile-build-app.sh` with `MOBILE_VAULT=1`: one library per processor type, 16 KB alignment, vault exports; `VaultLibraryTest` |
| AZ-4025 AC-2 | `mobile-check-no-vault.sh`, `layering.py`, step 5 of `mobile-check-apk.sh` |
| AZ-4025 AC-3 | `mobile-check-bindings.sh` |
| AZ-4025 AC-5 | `VaultLibraryTest.the_library_in_the_app_opens_the_vectors_of_the_vault`, Android 15 with 16 KB pages |
| AZ-4025 AC-6 | The job `mobile-vault`, without the emulator |
| AZ-4026 AC-1 | `opening::a_vault_is_made_once_and_only_with_a_strong_passphrase`, `a_lost_answer_…`, `neither_a_lock_nor_a_phone_without_space_…` |
| AZ-4026 AC-2 | `opening::the_passphrase_and_the_recovery_key_open_the_vault_and_a_wrong_one_is_reported_once`, `a_damaged_header_opens_nothing`. The time on the low-end phone: not measured (N17, N18) |
| AZ-4026 AC-3 | `files::files_come_back_as_they_were_and_the_server_never_sees_them`, `vault_phone::two_phones_share_a_vault_through_the_real_server`; 100 MiB in the vault core's own test |
| AZ-4026 AC-4 | `files::a_file_above_the_servers_limit_is_refused_before_anything_is_sent` |
| AZ-4026 AC-5 | `files::a_file_changed_on_the_server_is_never_saved` |
| AZ-4026 AC-6 | `files::the_lock_stops_a_file_that_is_being_encrypted`, `opening::the_lock_and_a_sign_out_end_the_use_of_the_vault`; wiped keys in the vault core's tests. Memory of the app on a phone: not measured, needs the screen |
| AZ-4026 AC-7 | The search through both phones' files in `two_phones_share_a_vault_through_the_real_server` |
| AZ-4026 AC-8 | `files::names_are_checked_before_anything_is_sent_and_listed_as_a_person_expects`, `a_renamed_file_still_opens_and_a_damaged_entry_can_be_deleted` |
| AZ-4026 AC-9 | `opening::another_vault_is_refused_until_the_person_says_that_it_is_expected` |

**Not built as the tasks say**, after the owner's direction of 2026-12-02 (tests of our own logic only, a fast CI): no emulator in
CI and no second set of the cases on an emulator against the server. `VaultLibraryTest` is run by hand before a release of v1.2.

## Deliberate breaks

| Break | Outcome |
|-------|---------|
| The v1.2 app checked as v1.0 | refused: `vault exports 1, MOBILE_VAULT=0` |
| A renamed call of `PhoneVault` without new Kotlin | refused by `mobile-check-bindings.sh` |
| `vault-core` as a dependency of `mobile_backup` | refused by `mobile-check-no-vault.sh` and by two rules of `layering.py` |
| A changed byte in the vectors, run in the app | caught: `ChunkAuthFailed` |

## Size of the library

| Processor type | v1.0 | v1.2 |
|---|---|---|
| arm64-v8a (nearly every phone) | 8.0 MB | 12.3 MB |
| armeabi-v7a | 5.7 MB | 8.9 MB |
| x86_64 (emulator) | 8.6 MB | 13.3 MB |

## Code Review Verdict: PASS

`reviews/batch_238_loop2_review.md`

## Test Suite

The jobs of CI that this batch touches, on the workstation, 2026-12-16: **green**. Lint; the 459 tests of `mobile_vault`,
`mobile_backup`, `sync-core` and `vault-core`; the vault core in V8 and through Kotlin; the suite `pipeline_vault`; bindings;
layering, licences and offline SQL; the whole job `mobile` for the v1.0 app, and the library and release app of v1.2. The full run
with coverage comes before the branch is pushed. After the rebase onto `865d447` the server's suites passed too (1,383 tests).

## Discovered during implementation

- iOS: the vault has no task yet for its library and its screen (E-28). The crate is written for both: it has no Android code.

## Commit

`[AZ-4025] [AZ-4026] Vault: the phone's library and its calls`

## Next Batch: AZ-3954_web_vault_page, once its screens are approved
