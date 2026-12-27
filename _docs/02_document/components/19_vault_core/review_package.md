# Vault: package for the external review (AT-19-2)

**State**: ready to hand over (batch 237). **The review has not started**: no firm is booked (`OPERATOR_TODO.md` N20), so
AT-19-2 is `NOT-RUN(EXT)` and v1.2 must not ship (AC-62). Nothing in this file stands in for the review. The plan agreed with
the owner (2026-11-12) is in `description.md` section 11, point 1.
**Handed over to**: nobody yet (the firm, the date and the commit it got go here).
**Format**: `format_version` 1, `vault_format.md` 2.3.0 (2026-12-16). Make this package again when either changes.

## What to review

| # | Item | Where | State |
|---|------|-------|-------|
| 1 | The bytes: vault header, file envelope, chunk stream, encrypted names, the record a device keeps | `../../contracts/19_vault_core/vault_format.md` | 2.3.0, 2026-12-16 |
| 2 | The operations, their errors and what a caller must do | `../../contracts/19_vault_core/vault_core_api.md` | 4.0.0, 2026-12-16 |
| 3 | The construction and its reasons; risks and open points | `description.md` sections 3, 7 and 11 | 2026-12-16 |
| 4 | The code: `no_std`, no I/O, one crate for the browser and the phones | `src/vault-core/src/` | batch 237 |
| 5 | A second implementation, written from item 1 alone, and the vectors it makes | `src/vault-core/oracle/vault_oracle.py`, `src/vault-core/vectors/vault-v1.json` | AZ-4015 |
| 6 | Damaged inputs: 10,000 headers and 10,000 files on every run; two fuzz targets | `src/vault-core/src/{tests,create/tests/tamper,file/tests/hostile}.rs`, `src/vault-core/fuzz/` | AZ-4016 |
| 7 | Keys in memory after a lock; memory and time | `src/vault-core/tests/{wiping,memory}.rs`, `_docs/03_implementation/spikes/{AZ-4005_argon2_timing,AZ-4013_vault_in_a_worker}.md` | AZ-4012, AZ-4017 |
| 8 | Two devices with this crate on the real server: what the server stores, swapped files, a changed passphrase, an old header | `src/server/tests/pipeline_vault.rs` | AZ-3928 |
| 9 | The decisions that shaped the format: D9, D48 to D54 | `_docs/02_task_plans/{vault-format-v1,az-4005-vault-memory-limits}/decisions.md`, change log of item 1, ADR-007, risk R35 | 2026-12-16 |
| 10 | The two clients: what they do with keys, passphrase and recovery key, and when they lock | `src/web/src/lib/vault/`, `src/mobile_vault/`, `src/mobile/android/app/src/vault/`; `../../contracts/17_android_app/vault_channel.md` | AZ-3954, AZ-4027 |

How to run items 5 to 7: `src/vault-core/ci/vault-core-ci.sh native` and `wasm`; `src/vault-core/fuzz/run.sh header` and `entry`.

## Questions for the reviewer

1. Is the chunk stream sound as used: `aead-stream` (STREAM, BE32, 19-byte random prefix) over XChaCha20-Poly1305, one random
   key per revision? The crate has no audit, and the 2020 audit of `chacha20poly1305` may not cover XChaCha. If the answer is
   no, libsodium `secretstream` replaces it.
2. Is it enough that a header proves itself only after the vault key is open: the key commitment first, then a keyed BLAKE3
   over all bytes before it (D49)? Neither wrap covers the other fields.
3. The folder of a file is authenticated nowhere, so the server can move, hide and duplicate entries. The client notices two
   files with swapped contents, because the encrypted name carries the file's id (D50). Is that limit acceptable?
4. Rollback: a device remembers the newest header it opened (D53), but not the newest revision of each file. A server can give
   an older revision of one file as the current one. Is that limit acceptable?
5. The browser: the memory of the module cannot be wiped for certain, so the page ends the Worker at each lock. zxcvbn copies a
   new passphrase and does not wipe the copies.
6. Argon2id at 64 MiB, 3 passes, one lane, instead of the 4 lanes of RFC 9106: WebAssembly has no threads here.
7. The Android app: after the lock the vault key is gone from the memory of the process, but the typed passphrase and the
   recovery key are not. They pass through Flutter's text field, its messages and the Android keyboard interface, which have
   no way to wipe a text. Is that acceptable, or must the two be typed in a field of our own outside Flutter?
8. Excel and Word files of a vault are edited in the page (AZ-4937): the decrypted file is in the memory of the page, of two
   Workers and of two third-party engines (`betteroffice-xlsx`, `@betteroffice/docx`) that parse it, until the editor is
   closed. A new version keeps the file's id and stored name and gets a key and a nonce prefix of its own. Is that sound?
   See `src/web/src/lib/vault/editing.ts`, `encryptVersion` in `engine.ts`, and `src/web/src/lib/live/room/`.

## Results

| Check | Result | Date |
|-------|--------|------|
| Vectors natively, in V8 and through Kotlin | equal, byte for byte | 2026-12-16 |
| 10,000 damaged headers, 10,000 damaged files | none opened; the same errors natively and in V8 | 2026-12-16 |
| Fuzzing, 10 minutes per target | headers 18.7 million inputs, files and names 53.0 million; no panic, no input over a second, 103 MB of memory | 2026-12-16 |
| Keys in memory after lock and drop, native | none of 10 keys found, optimised build included | 2026-12-16 |
| Memory for a file | one encrypted and one decrypted chunk (below 3 MiB at 1 MiB chunks) | 2026-12-16 |
| A 100 MiB file encrypted, opened again with the passphrase and with the recovery key (AT-19-1) | equal content both times | 2026-12-16 |
| Two devices on the real server: names, content, passphrase and recovery key in its tables | none found | 2026-12-16 |
| Memory of the Android app (every writable page, debug build, Android 14 emulator): the vault key | 1 copy while the vault is open, none after the lock | 2026-12-17 |
| The same memory after the lock: the typed passphrase; the recovery key shown when the vault was made | 10 copies (7 half a minute later, with the app sent to the back and opened again); 1 copy | 2026-12-17 |
| Unlock, p95 | Chromium 163 ms, WebKit 198 ms on the workstation; moto g24 0.45 s | 2026-12-15, 2026-12-16 |
| Unlock on the server's CPU; Safari; Swift | `NOT-RUN(HW-REF)`, `NOT-RUN(H-MAC)`, `NOT-RUN(H-MAC)` | |

## Findings

One row per finding of the reviewer. A finding is resolved only by a commit or a decision named here. v1.2 ships only with the
report received and no open row.

| # | Severity | Finding | State | Resolved by |
|---|----------|---------|-------|-------------|
| | | none received yet | | |

## What the vault does not protect against

For the product text; the vault page (AZ-3954) shows the short form where a vault is created.

**Short form:** Your files and their names are encrypted on your device, and the server never gets the key. The server still
sees how many files there are, how big they are and when they change. If you lose both the passphrase and the recovery key,
nobody can open the vault, the administrator included.

**In full:**

1. **Guessing the passphrase.** The encrypted vault key lies on the server. Whoever gets a copy of the database, a backup or the
   server itself can try passphrases on their own machines for as long as they like, and no limit of the server slows them.
   Each try costs 64 MiB of memory and three passes of Argon2id. A passphrase made by the app holds; one you choose is as
   strong as it is hard to guess.
2. **What the server still sees.** The number of entries, the size of each file, which folder each entry lies in, how often and
   when files are added, changed and opened, and from which address. It does not see names, their length, or the content.
3. **What the server can still do.** It can delete or hide files, put a file into another folder, or give an older version of a
   file as the newest. It cannot read a file, change its content or put a file of its own into the vault unnoticed.
4. **The web page comes from the same server.** A server that is taken over could send a changed page that records the
   passphrase. The phone apps do not have this weakness: their code does not come from the server.
5. **An unlocked device.** While the vault is open, the keys are in the memory of the device. Software that controls the device
   can read them.
6. **Files that were outside the vault before.** A copy that was once uploaded to an ordinary folder may remain in older
   versions, in the trash and in the server's backups until they expire.
