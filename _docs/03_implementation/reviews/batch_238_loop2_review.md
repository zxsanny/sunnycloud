# Code Review Report
**Batch**: AZ-4025_mobile_vault_core_library, AZ-4026_mobile_vault_operations | **Date**: 2026-12-16 | **Verdict**: PASS

## Findings

None open. Found and fixed before this report:

| # | Severity | Category | File | Title |
|---|----------|----------|------|-------|
| 1 | High | Bug | `src/mobile_vault/src/phone_vault.rs` | `create` could lose the recovery key: when the phone was full, or the vault was locked meanwhile, the call failed after the server had the vault, and nobody ever saw its key. After that point nothing fails the call any more |
| 2 | Medium | Bug | `src/mobile_vault/src/phone_vault.rs` | A full phone could not open a vault it knows, because the same record was written again. It is written only when it changed |
| 3 | Medium | Bug | `src/mobile_vault/uniffi.toml` | The Kotlin of the new errors did not compile: a field named `message`. Found by the app build, not by the binding check, which only compares text |
| 4 | Medium | Bug | `src/mobile_backup/src/backup_core.rs` | A cancelled backup could drop the client that a vault call had just made. Only the cancelled client is dropped |

## Checked

- **Secrets**: no log line has a name, passphrase, key or content; errors of the host are logged by kind only, since their text may
  name a file. The working files hold encrypted content, and a test searches every file of both phones.
- **Order of saving a file**: the whole file is checked before its first byte goes to the app the person chose. It costs a second
  decryption and needs room for the encrypted file once.
- **Tokens**: the vault uses the backup's one client, so there is one owner of the token renewal.
- **Known limit**, in the contract: cancelling a backup run ends a vault transfer that is running; the person has to start it again.
- **Architecture**: `mobile_vault` uses `mobile_backup` of its own layer. `module-layout.md` names it: one library per app is the
  reason (ADR-013, two libraries would be two runtimes).
