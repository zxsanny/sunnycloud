# Batch 164, AZ-4540, loop 1: 04 `KeyringTransfer` v2 (D19 one seal in 04, D20 reload in place)

Worker notes for the 04_blobstore part. The contract in `src/contracts/src/blobstore/keys.rs` was implemented as
written; nothing outside the owned files was changed. 21 does not compile against the new trait until its worker
updates it (expected).

## 1. Sealing (D19)

- `src/components/04_blobstore/src/keyring/sealed.rs`
  - `:34` label `sunnycloud key ring transfer v2`; `:133` `info()` = label || data server id (16 bytes) || version
    (i64 BE). Suite id byte and AAD unchanged.
  - `:37`, `:38`, `:151` `encode`, `:180` `decode`: plaintext format 2 = magic `SCKR`, version `2`, current id, key
    count, entries, key check length (u32 BE), key check, then `extra` to the end. Format 1 removed.
  - `:71` `seal(ring, check, extra, recipient, context)`, `:98` `open(sealed, recipient, context)`; a context
    mismatch fails the HPKE open, so it is `Rejected` before anything is written. `OpenedRing.extra` is `Zeroizing`.
- `src/components/04_blobstore/src/keyring/transfer.rs:33` `seal_ring(recipient, context, extra)`, `:60`
  `install_sealed_ring(sealed, recipient, context) -> InstalledRing`.

## 2. Key pair on the port

- `sealed.rs:53` `new_recipient()` (former `generate_recipient_key_pair`, now `pub(crate)`), `:65`
  `check_recipient()` = `PublicKey::from_bytes(..).is_ok()` (X-Wing: the ML-KEM-768 part runs the FIPS 203 modulus
  check, so the KEM does refuse some 1,216-byte inputs).
- `transfer.rs:19`, `:26` inherent methods; `:141` trait impl with all four methods.
- `src/components/04_blobstore/src/lib.rs:60` and `keyring/mod.rs` no longer export `generate_recipient_key_pair`.

## 3. Reload in place (D20)

- `keyring/mod.rs:51` `ring: RwLock<Option<Arc<KeyRing>>>`; `:121` `loaded()` clones the `Arc` and releases the lock
  (poisoned lock -> logged, `None`, so `KeyUnavailable` / the caller's "no ring" path, never a panic); `:132`
  `replace_ring()`; `:142` `load_committed()` = read `.keycheck` + `KeyRing::load_folder` + `compare_with_ring`
  without writing; `:117` `load_and_verify` keeps a ring that is already stored (`get_or_insert_with`), so a start
  that raced an install never overwrites the newer ring; `:262` poisoned-lock error for writers (`Unexpected`).
- Readers changed: `wrap_data_key`, `holds_key`, `unwrap_data_key` (`mod.rs`), `rewrap_batch` (`rewrap.rs:23`),
  `seal_ring` (`transfer.rs`). `stored/mod.rs` uses `holds_key` and needed no change.
- `transfer.rs:125-136`: after `current` is written, under `install_lock`, reload, swap, return the loaded view and
  `extra`. Reload failure is logged (`key ring reload after the install failed`), the old ring stays, the call is
  `Unexpected`. A fresh data server (`FileMissing` at start) gets its first ring here. `MasterSecret` stays
  non-`Clone` (the ring is shared through `Arc`).

## 4. Docs

- `_docs/02_document/contracts/04_blobstore/keyring-transfer.md`: version 2.0.0, shape (four methods, `SealContext`,
  `InstalledRing`), `info`, plaintext format 2, key pair on the port, new section "Reload in place (D20)", invariant
  "loaded at the next start" replaced, log lines. Last Updated stays 2026-12-06.
- `_docs/02_document/components/04_blobstore/description.md`: the `KeyringTransfer` row and the key check paragraph.
- Doc comments in `sealed.rs`, `transfer.rs`, `mod.rs`.

## 5. Tests (real files, real PostgreSQL, real HPKE)

Updated call sites: `tests/keyring/transfer.rs`, `tests/keyring/transfer_support.rs` (data server id, `context()`,
key pair from `new_recipient`, `VERSION = 7`), `tests/transfer_logs/main.rs`.

New, all passing:

- (a) `transfer_context::a_bundle_for_another_data_server_id_or_version_is_rejected_and_writes_nothing`
- (b) `transfer_context::the_callers_bytes_round_trip_and_are_not_in_the_sealed_bytes`,
  `transfer_context::an_empty_extra_round_trips_as_empty`
- (c) `transfer_reload::the_same_keyring_serves_a_new_key_right_after_the_install`
- (d) `transfer_reload::a_fresh_data_server_whose_start_found_no_keys_installs_and_then_unwraps`
- (e) `transfer_reload::a_reload_failure_keeps_the_loaded_ring_and_is_unexpected` (deterministic, no hook: a
  committed key file `1.key` is overwritten with other material before the second install; the install leaves known
  ids' files alone, so the reload reads it and fails with `KeyCheckMismatch`, mapped to `Unexpected`)
- (f) `transfer_context::check_recipient_accepts_a_made_key_and_refuses_one_the_kem_refuses` (`[0xff; 1216]` fails
  the ML-KEM modulus check)

## Commands (from `src/`)

- `cargo clippy --locked -p sunnycloud-blobstore --all-targets -- -D warnings`: clean.
- `cargo test --locked -p sunnycloud-blobstore --tests --no-fail-fast`: all binaries pass (keyring 38 passed,
  transfer_logs 1 passed, every other binary green; `reader_gib` 1 ignored as before).
- `cargo test --locked -p contracts`: pass.
- `rustfmt --edition 2024` on the changed files only.

## Choices where another reading was possible

- HPKE label bumped from `... v1` to `... v2` along with the format (nothing deployed). Unclear: the task said "the
  fixed label"; keeping `v1` would also have met it.
- Reload failure keeps the committed files on disk (they are not rolled back); the next start reads the same files.
  Clear (D20: "keeps the previously loaded ring").
- `load_and_verify` never replaces a ring already stored (keeps OnceLock's first-wins semantics), so a concurrent start
  cannot overwrite a ring an install swapped in. Clear.
- Every reload error maps to `Unexpected` (also a `KeyCheckMismatch` from the reload). Clear (D20).
- `check_recipient` is a pure KEM parse; it does not check the key against a known data server. Clear.
- `InstalledRing.keyring` is the loaded ring's view (ids from the ring), not the key check's id list. Clear (D20).
- New tests live in two new files (`transfer_context.rs`, `transfer_reload.rs`) to keep `transfer.rs` under 500 lines.
