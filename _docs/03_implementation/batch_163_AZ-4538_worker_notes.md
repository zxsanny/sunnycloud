# Batch 163, AZ-4538: worker notes

Task: the master key ring sealed to a data server's own key pair (D11), with the construction the owner chose in D17
(HPKE base mode, X-Wing, HKDF-SHA256, ChaCha20Poly1305), and the contract change to a 1,216-byte public key.

**Result**: built and tested. Nothing stopped the work. All checks pass. One check is still for the parent: the
migration gate (`scripts/ci/check-migrations.sh` on a throwaway database). I did not run it.

## Dependency

| Fact | Value |
|------|-------|
| Crate | `hpke = "=0.15.2"`, workspace dependency in `src/Cargo.toml`, used by `sunnycloud-blobstore` only |
| Features | `default-features = false`, `alloc, mlkem, x25519, chacha, hkdfsha2, getrandom`. **`x25519` is needed in addition to the reviewer's count**: `hpke` 0.15.2 `src/kem.rs:33-35` exports `XWing` and `XWingRejectNonContrib` only with `all(feature = "mlkem", feature = "x25519")` |
| New crates in `Cargo.lock` | **12** (543 -> 555): hpke 0.15.2, keccak 0.2.2, kem 0.3.0, ml-kem 0.3.4, module-lattice 0.2.4, sha3 0.12.0, shake 0.1.0, sponge-cursor 0.1.0, turboshake 0.7.1, x-wing 0.1.1, x25519-dalek 3.0.0, zeroize_derive 1.5.0 (curve25519-dalek 5, chacha20poly1305 0.11.0, getrandom 0.4 were already in the tree) |
| `scripts/ci/audit.sh` | OK (advisories, bans, licences, sources, layering) |

## Key sizes (from the crate)

| Item | Size | Source |
|------|------|--------|
| Public key (`DataServerPublicKey`, `seal_ring` argument) | 1,216 bytes, `contracts::RECIPIENT_PUBLIC_KEY_LEN` | `hpke` `src/kem/xwing.rs:24,121` (`U1216`); checked at compile time by the `Array -> [u8; 1216]` conversion in `sealed.rs` |
| Private key (`RecipientSecret`) | the 32-byte seed, unchanged | `xwing.rs:79-100`: `PrivateKeyRejectNonContrib::from_bytes` takes exactly the 32-byte seed and derives the key |
| Encapsulated key | 1,120 bytes | `xwing.rs:25,145` |

## What was built, per AC

| AC | Where |
|----|-------|
| AC-1 sealed for one recipient | `src/components/04_blobstore/src/keyring/sealed.rs:58` (`seal`: HPKE base mode, `XWingRejectNonContrib`, `HkdfSha256`, `ChaCha20Poly1305`, suite id byte first and as AAD, fixed `info` label), `:83` (`open`: suite id, length, encapsulated key, open, plaintext layout, and every key verified against the enclosed key check file; any failure `Rejected`); `transfer.rs:48` opens before anything is read or written |
| AC-2 adds, never replaces | `src/keyring/transfer.rs:38` (`install_sealed_ring`): `:56` `compare_with_ring` against the data server's own `.keycheck` (a known id with other material, or no shared id, is `KeyCheckMismatch` before any write); only new ids are written; known ids never rewritten, nothing removed |
| AC-3 all or nothing | `transfer.rs:77` key files (`key_folder.rs:65`, each through `replace_file`: temp, sync, rename, folder sync), `:80` `.keycheck` (the commit point), `:89` `current`; loader `ring.rs:52` (`load_folder`) takes only the key files whose id `.keycheck` holds (`key_folder.rs:27`), so a cut before the key check loads the old set |
| AC-4 no key bytes in clear | `RecipientSecret`/`SealedRing` keep their placeholder `Debug`; plaintext and opened bytes in `Zeroizing`; errors carry a `BlobFault` with a class only (`error.rs` `transfer_error_from_key`, `transfer_error_from_io`); log lines are fixed messages without fields |
| Key folder and start | `src/keyring/mod.rs:69` `MasterKeyring::with_key_folder`; `mod.rs:97` `load_and_verify` with a key folder: volume, `.keycheck`, then `KeyRing::load_folder`; the existing `update_key_check` then runs as before. The folder is created `0700` (`key_folder.rs:71`), files `0600` (`volume_file::replace_file`) |
| Key pair | `sealed.rs:46` `generate_recipient_key_pair()`: a 32-byte seed from `getrandom::fill` (a failure is `Unexpected`, no panic), its public key; exported from the crate root. Not a port (see interpretation 6) |

Contract change: `src/contracts/src/blobstore/keys.rs` (`RECIPIENT_PUBLIC_KEY_LEN`, `seal_ring(&[u8; RECIPIENT_PUBLIC_KEY_LEN])`,
doc of `SealedRing` and `RecipientSecret`), `src/contracts/src/data_server/model.rs` (`DataServerPublicKey(pub [u8; 1_216])`).
The constant forced two more contract files: `src/contracts/src/blobstore/mod.rs` and `src/contracts/src/lib.rs` (re-export).
Nothing else in the workspace used these types, so no caller changed.

Migration pair: `src/migrations/20261206100000_resize_dataserver_public_key.up.sql` (check `octet_length(public_key) = 1216`)
and `.down.sql` (back to 32; the revert fails while a 1,216-byte key is stored, on purpose: it must not drop keys).

## Tests (real files, real PostgreSQL 18, real HPKE)

| AC | Test | Result |
|----|------|--------|
| AC-1 | `tests/keyring/transfer.rs:19` another data server, the wrong private key, a changed suite id, encapsulated key, ciphertext and tag byte, a truncated and an empty seal: all `Rejected`, neither data server has a file; then the right key installs (2, [1, 2]) | pass |
| AC-2 | `transfer.rs:81` ring {1, 2} then {1, 2, 3} with current 2: 3 added, `1.key` and `2.key` same bytes and inode, `3.key` holds key 3, folder `0700`, files `0600`; a fresh start loads (2, [1, 2, 3]) from the folder and unwraps a data key the main server wrapped | pass |
| AC-2 | `transfer.rs:143` a ring from another installation whose id 2 differs: `KeyCheckMismatch`, every file unchanged | pass |
| AC-3 | `transfer.rs:200` cut before the key check (old `.keycheck` and `current` back, a partial `4.key.tmp`): start loads (2, [1, 2]), a wrap under 3 is `KeyUnavailable`. `transfer.rs:224` cut after the key check (old `current` back): start loads (2, [1, 2, 3]) | pass |
| AC-4 | `transfer.rs:244` sealed bytes hold no key, `Debug` of sealed ring, secret and errors are placeholders. `tests/transfer_logs/main.rs:47` (own binary, capturing subscriber): seal, refused install and install log their lines, none holds key, seed or sealed bytes | pass |

The cut is simulated by putting the earlier files back over a finished install, which is exactly the state between two
writes (the writes are ordered and each is atomic). No fault hook was added.

## Commands run

| Command (from `src/` unless noted) | Result |
|---------|--------|
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | clean |
| `cargo test --locked -p contracts` | 12 passed, 0 failed |
| `cargo test --locked -p sunnycloud-blobstore --tests --no-fail-fast` | 24 binaries, 321 passed, 0 failed, 1 ignored (`reader_gib`, release-only by design) |
| `cargo test -p sunnycloud-blobstore --test keyring` | 29 passed (6 new) |
| `rustfmt --edition 2024 --check` on the 17 Rust files I wrote or changed | clean |
| `python3 scripts/ci/layering.py src` (repo root) | OK, 19 rules hold |
| `scripts/ci/audit.sh` (repo root) | OK |

One earlier run without `--no-fail-fast` stopped on `barrier::idle::an_uncontended_write_is_acknowledged_within_twenty_milliseconds`
(a 20 ms timing bound, run while the workspace build was still busy); the full rerun passed it. Not related to this task.

## Interpretations

| # | Question | Spec ref | What I did | Clear? |
|---|----------|----------|------------|--------|
| 1 | Where the key folder comes from | Scope "one folder", brief "keep existing settings working" | A constructor `MasterKeyring::with_key_folder(config, folder, db, audit)`, not a config key: `BlobstoreConfig` is built by struct literal in tests of 02, 03, 05, 08, 20 (outside my files), and the setting would belong to `sc_config` (forbidden). AZ-4521 adds the setting and calls this constructor | clear |
| 2 | Where the current id lives on a data server | Scope "the current id" | A `current` file in the key folder, written **after** `.keycheck`. A cut between them loads the new key set with the previous current id (an id both sets hold). Before the key check instead would make a cut load the old set with a current id it may not hold | unclear: parent to confirm that "never a mix" means the key set |
| 3 | Which key check the data server keeps | Scope "seals ... the key check file" | The received key check file verifies the received keys (else `Rejected`); the data server's own `.keycheck` gets fresh entries for new ids (as `create_key_check`/`update_key_check` do), so its check never names an id it has no file for | clear |
| 4 | A ring that shares no id with the held key check | AC-2, AZ-4511 scope "accepted only when a key it already holds verifies it" | `KeyCheckMismatch` (the existing `compare_with_ring` rule) | clear |
| 5 | Log lines with key ids | AC-4 "only key ids are logged" | The `sc_observability` field schema has no key id field (shared, forbidden), so the lines carry no ids at all. Adding `key_id` is a shared change for later | unclear |
| 6 | Key pair function | brief | `generate_recipient_key_pair()` exported by 04 (not a port; the contract has no place). 21 cannot import 04 (ADR-015). Proposal: AZ-4521 calls it in the composition root at first start and hands the seed and public key to 21; or 21 makes the pair itself with `hpke` (AZ-4511 already adds that dependency for its bundle) | unclear: AZ-4511/AZ-4521 to choose |
| 7 | An invalid public key of the right length | contract | `seal_ring` is `Unexpected` (the KEM refuses it). 21's `join` should validate the key at enrolment (noted in `ports.md`) | unclear: AZ-4511 |
| 8 | Randomness failure | rules: no panic | The key pair seed uses `getrandom::fill` (typed error). The seal uses `hpke::single_shot_seal`, which panics only if the OS generator fails (the crate's `UnwrapErr(SysRng)`); avoiding it would need a hand-made RNG wrapper | clear, reported |
| 9 | Two installs at once | AC-3 | A `tokio::sync::Mutex` in the keyring serialises installs in one process | clear |
| 10 | `KeyDoctorCheck` on a data server | not in spec | Still reads the configured key settings only; a data server's doctor needs the key folder too (AZ-4521 wiring) | unclear: leftover for AZ-4521 |

## Docs changed

- `_docs/02_document/contracts/04_blobstore/keyring-transfer.md`: version 1.1.0, producer AZ-4538, public key size,
  sealing layout, key folder and start, cut behaviour.
- `_docs/02_document/contracts/21_data_server/ports.md`: public key 1,216 bytes (X-Wing), the new migration, the join
  check note.
- `_docs/02_document/components/04_blobstore/description.md`: ports table row for `KeyringTransfer`, key check on a
  data server.
- `_docs/02_tasks/todo/AZ-4538_keyring_transfer.md`: "Precise behaviour" section.

## For the parent

- Run `scripts/ci/check-migrations.sh` on a throwaway database (new pair `20261206100000_resize_dataserver_public_key`).
- Files outside the brief's list that the type change forced: `src/contracts/src/blobstore/mod.rs`, `src/contracts/src/lib.rs`.
