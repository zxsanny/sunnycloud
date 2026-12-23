# Contract: phone_vault — `PhoneVault`, the vault of a phone (crate `mobile_vault`) [v1.2]

**Component**: 17_android_app (crate `mobile_vault`, UniFFI to Kotlin and Swift)
**Producer tasks**: AZ-4025 (the library), AZ-4026 (the calls), AZ-4783 (several vaults)
**Consumer tasks**: AZ-4027 (Android vault screen); the iOS vault
**Version**: 2.0.0
**Status**: draft
**Last Updated**: 2026-12-23

## Purpose

`PhoneVault` joins the vault core (19), which holds the keys, with the transfers of `sync-core` (13) and the sign-in of `BackupCore` (`backup_core.md`). Everything is encrypted before it is sent and checked before it is saved. The app holds one `PhoneVault` beside its one `BackupCore`.

## The library

- From v1.2 on the app is built from the crate `mobile_vault`, which contains `mobile_backup`, `sync-core` and `vault-core`. The app of v1.0 and v1.1 is built from `mobile_backup`, which does not depend on the vault core and so cannot contain it.
- `MOBILE_VAULT=1` selects the v1.2 app in the build scripts and in Gradle. The file is `libmobile_backup.so` in both, so the Kotlin of the backup is the same and one library is loaded.
- The Kotlin of the vault is committed in `src/mobile/android/app/src/vault/kotlin/`; `mobile-check-bindings.sh` compares it with the Rust source, and `mobile-check-apk.sh` checks that the vault is in the v1.2 app only.

## Shape

Every call is async except the constructor, `forget_known_vault` and `lock`. Text goes in as it was typed.

| Call | Answer | What it does |
|---|---|---|
| `new(core, directory)` | handle | `directory` is the app's own and in no backup of the phone |
| `state()` | `Closed{vaults, max_file_bytes}`, `Open{vault}` | the vaults the person can open and the largest file of a new one, or the open one |
| `create(passphrase, name)` | the recovery key | the core's passphrase rules, a new folder in the root, the header. The vault is then open; a person can have any number of them. The key is answered once and kept nowhere |
| `unlock(vault, passphrase)`, `unlock_with_recovery(vault, key)` | `()` | one vault is open at a time: when it has opened, the one before is locked. A wrong passphrase or key is reported to the server once, without what was typed |
| `forget_known_vault()` | `()` | after `NotTheKnownVault`, when the person says the change is expected: the next `unlock` accepts exactly the header that was refused, once |
| `list(folder)` | `[VaultEntry]` | readable names, sorted; an entry whose name cannot be opened has `name: None` and comes last |
| `create_folder(parent, name)` | node id | |
| `rename(entry, name)` | `()` | a file keeps its file id |
| `delete(entry)` | `()` | to the server's trash; works for an unreadable entry |
| `add_file(folder, name, source, progress)` | `()` | encrypts into a working file, then uploads that |
| `save_file(entry, target, progress)` | `()` | downloads the encrypted file, then decrypts it into `target` |
| `lock()` | `()` | wipes the keys at once, also under a running call, which ends `Locked` |

`ListedVault`: `{id, root, name, shared_by?, read_only, in_trash}`. `id` is the server's id of an own vault and the share's id of a shared one. The own ones come first, oldest at the top.

`VaultEntry`: `{node_id, parent, kind, name?, plain_name?, listed, revision?, size?, updated_at?}`. `name` has the suffix the server gives a conflict copy, `plain_name` has not. The calls on an entry need `listed`. `size` is the encrypted size.

Progress counts both halves of a file: encryption and upload, or download and decryption.

## Errors (`PhoneVaultError`)

| What the app does | Errors |
|---|---|
| Sign in again, update, or try later | `NotSignedIn`, `UpgradeRequired{message}`, `ServerUnreachable`, `Failed` |
| Show the state anew | `NotOffered` (a server without the vault), `NoVault` (erased, or no longer shared), `ReadOnly`, `Locked`, `NotFound`, `ChangedMeanwhile` |
| Ask for other text | `PassphraseTooShort`, `PassphraseTooWeak`, `WrongPassphrase`, `RecoveryKeyIncomplete`, `WrongRecoveryKey`, `NameNotAllowed`, `NameTooLong{limit}`, `NameTaken` |
| Warn: not the vault this phone opened before, or an older copy | `NotTheKnownVault`, then `forget_known_vault` if the person confirms |
| Say that it cannot be opened | `VaultDamaged`, `VaultTooNew`, `FileDamaged` |
| Say what there is too little of | `OutOfMemory`, `PhoneFull`, `AccountFull`, `ServerFull`, `FileTooLarge{limit}` |
| Say that the other app's file failed | `FileUnreadable`, `SaveFailed` |

## Invariants

- No passphrase, recovery key, vault key, readable name or readable content is written to the app's files or logs. No key of the vault and no content crosses to Dart; names, the typed passphrase and the recovery key that is shown once do (`vault_channel.md`). The working files hold encrypted content only and are deleted when the call ends; what a killed app left is deleted when the app starts again.
- `target` gets nothing before the whole file was downloaded and its hash checked. If a later piece does not decrypt, `finish(false)` tells the host to delete what it has.
- The size limit is the server's, read when the vault is opened, and a larger file is refused before anything is sent.
- A vault upload carries its envelope in `client_meta` of the same commit and no `client_mtime` (D24).
- What the phone remembers of a vault (D53) is kept per server address, account and vault, own and shared ones apart, and tried in the order of `vault_core_api.md` (ADR-024). The record of the time with one vault is found by the vault's own id and moves at the next open. It holds no key. A phone that cannot store it still opens the vault.
- Every call for a file or folder of a shared vault goes through `/api/v1/received-shares/{share}` (`sync_api.md`, `within_share`). With `read_only` a change is refused before anything is sent; the server refuses it in any case.
- After a sign-out, or when another account signs in, the vault is locked.
- The vault uses the one connected client of `BackupCore`, so the tokens have one owner. Cancelling a backup run ends that client: a vault transfer that is running then fails with `ServerUnreachable`, and the next call gets a new client.

## Non-Goals

- Changing the passphrase: on the web page only.
- Camera backup into the vault: never.
- When the app locks the vault by itself, and the screens: `vault_channel.md`.

## Tests

| What | Where |
|---|---|
| The rules above, against a server that misbehaves | `src/mobile_vault/src/tests/` |
| Two phones on the real server; their files are searched for secrets | `src/server/tests/vault_phone/` (suite `pipeline_vault`) |
| The vectors of 19 through the library in the app | `VaultLibraryTest` on an emulator, `MOBILE_VAULT=1` |

## Change Log

| Version | Date | Change | Author |
|---|---|---|---|
| 1.0.0 | 2026-12-16 | Initial contract | AZ-4025, AZ-4026 |
| 1.1.0 | 2026-12-17 | `None` has the size limit; what crosses to Dart | AZ-4027 |
| 2.0.0 | 2026-12-23 | Several vaults and shared ones (ADR-024, ADR-021): `state` lists them, `unlock` names one, a record for each; `ReadOnly` added, `VaultExists` removed; `forget_known_vault` is synchronous and accepts only the refused header (breaking) | AZ-4783 |
