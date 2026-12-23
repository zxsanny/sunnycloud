# Contract: vault_channel — the vault between native code and Flutter [v1.2]

**Component**: 17_android_app (Kotlin side and Dart side; the iOS vault implements the same channel in Swift)
**Producer task**: AZ-4027
**Consumer tasks**: the iOS vault (`_docs/02_tasks/backlog/ios-vault.md`)
**Version**: 2.0.0
**Status**: draft
**Last Updated**: 2026-12-23

## Purpose

The screens of the vault are shared Dart code, the vault is native (`phone_vault.md`). This channel exists only in the v1.2 app; `status_channel.md` says with `vault: true` that it is there.

## Channels

- MethodChannel `org.sunnycloud.backup/vault`: the commands.
- EventChannel `org.sunnycloud.backup/vault_status`: one full snapshot when Dart subscribes and after every change: `{open, transfers: [{id, name, adding, done, total}]}`. `total` is 0 until the work has begun. `open: false` also means: forget every name that is shown.

## Commands (Dart → native)

| Command | Arguments | Answer | What native code does |
|---|---|---|---|
| `state` | none | `{state: "closed", vaults: [vault], max_file_bytes}` or `{state: "open", vault, root}`, where `vault` is `{id, name, shared_by?, read_only, in_trash}` | asks the server for the person's vaults and keeps them: the other commands mean one by its `id`. An empty list: there is none |
| `suggestPassphrase` | none | six random words | |
| `create` | `passphrase`, `name` | the recovery key, 14 groups joined by `-` | from now on Android makes no picture of the screen |
| `recoveryKeyClosed` | none | `()` | pictures of the screen are allowed again, unless the Vault tab is on screen |
| `screenShown` | `shown` (bool) | `()` | while `true`, or while the recovery key is shown, Android makes no picture of the screen, also not for the list of open apps; Dart sends `true` when the Vault tab appears and `false` when it goes away, whatever the vault's state |
| `unlock` | `id`, `passphrase` | `()` | when it has opened, the vault that was open before is locked |
| `unlockWithRecovery` | `id`, `recovery_key` | `()` | |
| `forgetKnownVault` | none | `()` | after `NotTheKnownVault`, when the person says it is expected |
| `list` | `folder` | `[{id, folder, name?, plain_name?, size?, updated_at?}]` | keeps the rows: the other commands mean one by its `id` |
| `rename` | `id`, `name` | `()` | |
| `delete` | `id` | `()` | |
| `addFile` | `folder` | `()` when the file is in the vault | opens the phone's file picker first |
| `saveFile` | `id` | `()` when the file is saved | asks first where to save it |
| `cancelTransfer` | `id` (of a transfer) | `()` at once | the `addFile` or `saveFile` ends with `Cancelled` |
| `lock` | none | `()` | wipes the keys; files on their way end with `Locked` |

The field meanings are those of `phone_vault.md`; `updated_at` is RFC 3339.

## Errors

The code is the name of the `PhoneVaultError`, or:

- `Cancelled`: the person closed the dialog or stopped the file. The screen says nothing.
- `Invalid{field}`: an argument is missing.
- `NoVault` also when the last `state` had no vault with this `id`.

Details: `message` with `UpgradeRequired`; `limit` (bytes) with `FileTooLarge` and `NameTooLong`; `name` with every error of `addFile` and `saveFile`, and `size` with `addFile` when the other app told it. An unexpected failure is `Failed`; its cause stays in the device log.

## Invariants

- A passphrase and a recovery key cross once, as the argument or the answer of their own command. They are in no event and no error, and neither side stores or logs them. Dart empties the field after it was used and when the page closes. Neither Flutter nor the Android keyboard can overwrite a text in memory, so copies stay until the memory is used again or the app ends (measured 2026-12-17: `components/19_vault_core/review_package.md`, question 7). The keys are wiped at the lock.
- No key and no content of a file crosses to Dart.
- The rules for a passphrase and for a name are the library's. Dart shows the reason and has no rule of its own.
- The vault locks without a command, and an event says so: five minutes after the app left the screen (also when the phone slept), when the screen is closed for good, and at the sign-out.
- A listing that arrives after the lock is answered with `Locked`, also when another vault is open by then. A file on its way is in the events only while the vault it belongs to is open.
- `vaults` has the person's own ones first, oldest at the top, then those that others share. `shared_by` is the owner's name. The names of vaults are not secret (the server has them), so a lock does not clear them from the screen.

## Not here

- Changing the passphrase (web page only) and a camera backup into the vault (never).
- Sharing a vault, leaving one that is shared, restoring one from the Trash: on the web page.
- Creating a folder: `PhoneVault` can, the approved drawing has no button for it.

## Tests

| What | Where |
|---|---|
| Commands, events and the five minutes over a scripted vault | `src/mobile/android/app/src/testVault/` |
| The screens over a scripted channel | `src/mobile/test/vault_test.dart` |
| The app on a virtual phone with the real server and Android's file dialogs | `tests/consumer/android/test_vault.py` (`MOBILE_VAULT=1 E2E_API_VARIANT=vault tests/run.sh --profile android-emu`) |

## Change Log

| Version | Date | Change | Author |
|---|---|---|---|
| 1.0.0 | 2026-12-17 | Initial contract | AZ-4027 |
| 1.1.0 | 2026-12-20 | `screenShown`: no picture of the Vault tab in any state (additive) | AZ-4729 |
| 2.0.0 | 2026-12-23 | Several vaults (ADR-024): `state` has the list, `unlock` and `unlockWithRecovery` take the vault's `id`; error `ReadOnly`, no `VaultExists` (breaking; both sides are in one app) | AZ-4784 |
