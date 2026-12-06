# Batch 162, AZ-4512: worker notes

Task: hand out, check and install a stored file in its encrypted form (`StoredBlobs`), plus 04's `KeyringTransfer`.

**Result**: `StoredBlobs` is built and tested (AC-1 to AC-7). `KeyringTransfer` is **not built**: I stopped on the
`age` dependency, as the brief asked when the crate brings a large tree. Nothing about `age` is left in
`src/Cargo.toml` or `src/Cargo.lock` (both are byte for byte as before; the measurement was done and then reverted).

## Stopped: the `age` crate for `KeyringTransfer`

| Fact | Value |
|------|-------|
| Newest version | `age` 0.13.0, published 2026-12-01 (5 days before this batch) |
| X25519 in 0.13.0 | Deprecated in this release ("`age::x25519` encryption: `x25519::Recipient` deprecated, use `age::pq`"); gated behind the `legacy` feature. With `-D warnings` every use needs `#[allow(deprecated)]` |
| Raw 32-byte keys | No raw-bytes constructor: `x25519::Recipient` and `Identity` are built only from their Bech32 text (`age1...`, `AGE-SECRET-KEY-1...`), so 04 would also need `bech32` (already pulled by `age`) to turn the port's `[u8; 32]` into text |
| Smallest feature set that seals to X25519 | `default-features = false, features = ["legacy"]` |
| New crates in `Cargo.lock` | **50** (543 -> 593 packages): age, age-core, arc-swap, bech32, cookie-factory, find-crate, fluent, fluent-bundle, fluent-langneg, fluent-syntax, futures, hpke, i18n-config, i18n-embed, i18n-embed-fl, i18n-embed-impl, intl-memoizer, intl_pluralrules, io_tee, keccak 0.2, kem, mime_guess, ml-kem, module-lattice, nom 8, p521, pbkdf2, pin-project, pin-project-internal, proc-macro-error-attr3, proc-macro-error3, rust-embed, rust-embed-impl, rust-embed-utils, salsa20, scrypt, secrecy, self_cell, sha3 0.12, shake, sponge-cursor, toml 0.5, turboshake, type-map, unic-langid, unic-langid-impl, unicase, x-wing, x25519-dalek 3, zeroize_derive |
| Licences of the 50 | 17 `MIT OR Apache-2.0`, 16 `Apache-2.0 OR MIT`, 11 `MIT`, 3 `MIT/Apache-2.0`, 1 `Apache-2.0/MIT`, 1 `BSD-3-Clause`, 1 `Apache-2.0 OR GPL-2.0-only` (self_cell) |
| `scripts/ci/audit.sh` with it | passes (advisories, bans, licences, sources, layering) |
| `age` 0.12.1 (2026-07-14) instead | X25519 not deprecated, but about 80 new crates (it also pulls the older chacha20poly1305 0.10 line) |

What the owner or parent needs to decide (not chosen here): accept `age` 0.13 with its deprecated X25519 and 50 crates;
take `age` 0.12.1; seal with `x25519-dalek` plus the `chacha20poly1305` already in the tree (not the age format D11
named); or move to `age::pq` keys, which changes the port (`[u8; 32]` keys no longer fit).

Second open point for `KeyringTransfer`, found while reading, to settle with the crate choice: where a data server
keeps the key files it receives. The loader (`keyring/ring.rs`) reads only `master_key_file` (id 1) and the
`master_key_ring` `id=path` list from configuration, so a key id the configuration does not name in advance cannot be
loaded at the next start. My proposal: `install_sealed_ring` writes into a key folder handed to its constructor
(the place AZ-4517 creates), one file per id, the key check file written last as the commit point, and the wiring
(AZ-4521) builds `master_key_file`/`master_key_ring` from that folder. Not built.

## What was built, per AC

| AC | Where |
|----|-------|
| AC-1 stored form unchanged, by id, whole or range, past the end refused, nothing decrypted | `src/components/04_blobstore/src/stored/mod.rs:187` (`stored_len`), `:195` (`open_stored`: one open file, range check, seek), `src/stored/stream.rs:51` (stream of the stored bytes; a file that ends early is an error item) |
| AC-2 candidate checked: every chunk, last-chunk mark, length | `src/stored/check.rs:25` (`check_file`, through `OpenedBlob::from_file`, `src/reader/file.rs:54`, the reader's own header, unwrap and chunk verification; no new digest) |
| AC-3 install all or nothing, durable before reported | `src/stored/stage.rs:35` (staging file `<id>.stage-<16 hex>`), `:88` (`receive`: size-capped, synced), `:67` (`install`: rename then folder sync), `:74` (`discard` on every non-install), `src/stored/mod.rs:127`, `:145` |
| AC-4 a good copy is never overwritten | `src/stored/mod.rs:231` (`offer` checks the held file first; `Passed` gives `KeptHeld`) |
| AC-5 repair clears the mark (main server) | `src/stored/mod.rs:69` (`with_unavailable_marks`), `src/stored/mark_repo.rs:8` (clears only a committed row's mark) |
| AC-6 files in motion | per the contract this is the callers' rule (see interpretation 1); 04 writes no finding and no mark from any stored-form call |
| AC-7 key not held | `src/keyring/mod.rs:128` (`holds_key`), looked up first in `check_held` (`src/stored/mod.rs:225`) and `offer` (`:238`) |

Other changes: `src/reader/file.rs` (`OpenedBlob::open` now delegates to `from_file`), `src/writer/mod.rs` and
`src/writer/volume.rs` (`admit`, `create_folders`, `sync_folder` made crate-visible for the staging path),
`src/lib.rs` (module and `pub use FileStoredBlobs`). Not wired into the server binary (AZ-4521).

## Tests (`src/components/04_blobstore/tests/stored/`, real PostgreSQL 18 and a real volume)

| AC | Test | Result |
|----|------|--------|
| AC-1 | `handout.rs:13` 0 bytes, one chunk, many chunks; whole, first, middle, last, across and past the end; no new file on the volume. `handout.rs:57` absent file | pass |
| AC-2 | `checks.rs:40` five candidates as the held file: only the good one `Passed`. `checks.rs:65` the four bad ones offered over a damaged file: `Rejected`, file and folder unchanged, then the good one `Installed` | pass |
| AC-3 | `install.rs:13` body cut halfway (`Io`), one byte short and one byte long (`SizeMismatch`): nothing present, no file left. `install.rs:45` a staged file left by a crash is not the blob (`BlobMissing` for length, check and read); the next offer installs and a fresh instance reads it back | pass |
| AC-4 | `checks.rs:103` the same and another file's bytes offered over a passing file: `KeptHeld`, same inode, same bytes | pass |
| AC-5 | `install.rs:86` damaged and missing file, marked by a read, repaired on the main server: blake3 of the plaintext equals the original, marks cleared. `install.rs:139` a data server installs without touching the database | pass |
| AC-6 | `motion.rs:18` uploading row with a partial file, `motion.rs:72` gc_pending row whose file is gone: no finding, no mark, nothing installed | pass |
| AC-7 | `keys.rs:18` record under key 2, ring with key 1 only: `KeyNotHeld` for the held file and an offer, also when the held file is damaged; no finding, no mark, nothing changed; with a ring holding key 2: `Failed`, repaired, `Passed`. `keys.rs:64` missing file under a key not held: nothing installed | pass |

## Commands run

| Command (from `src/` unless noted) | Result |
|---------|--------|
| `cargo clippy --locked -p sunnycloud-blobstore --all-targets -- -D warnings` | clean |
| `cargo test --locked -p sunnycloud-blobstore --tests` | 23 binaries, 312 passed, 0 failed, 1 ignored (`reader_gib`, release-only by design) |
| `cargo test --locked -p sunnycloud-blobstore --test stored` | 13 passed |
| `rustfmt --edition 2024 --check` on the 17 files I wrote or changed | clean |
| `python3 scripts/ci/layering.py src` (repo root) | OK, 19 rules hold |
| `scripts/ci/audit.sh` (repo root), final tree without `age` | OK |
| `scripts/ci/audit.sh` with `age` 0.13 temporarily added | OK (then reverted) |
| `cargo tree` in a scratch project for `age` 0.13.0 and 0.12.1 | tree sizes above |

## Interpretations

| # | Question | Spec ref | What I did | Clear? |
|---|----------|----------|------------|--------|
| 1 | AC-6 says an offer for an uploading or collected file "is refused"; the contract says callers own that and 04 reads no upload or collection state, and `OfferOutcome` has no "refused" value | spec AC-6; `stored-form.md` invariants | Followed the contract (later, and the port has no such outcome). 04 never reports damage from these calls; a passing candidate for an unfinished upload cannot exist without the data key, and over a fully written one the held copy passes (`KeptHeld`). The AC-6 tests prove "no finding" only. The caller tasks (AZ-4513, AZ-4515, AZ-4516) must carry the refusal | unclear: parent to confirm |
| 2 | Does a `KeptHeld` offer clear the unavailable mark? | contract: "an `Installed` offer clears"; description: "cleared by a clean re-read" | Yes, on the main server: the held file passed its full check, and otherwise a stale mark keeps a repair loop offering forever. Recorded in `stored-form.md` | unclear |
| 3 | Mark clear fails after the file was installed | contract | Return `Io`; the file stays installed and durable, the next offer gives `KeptHeld` and clears the mark. Recorded in `stored-form.md` | clear |
| 4 | A held key id whose wrapped key does not open | contract errors list | Error `KeyUnavailable` (the record is wrong, not the file), not `Failed`; record size out of range is `OutOfRange`. Added to `stored-form.md` | clear |
| 5 | Missing file and key not held | AC-7, Risk 2 | Key looked up first: `KeyNotHeld` (nothing installed) | clear |
| 6 | `stored_len` not matching the record's file length | contract | `Rejected` before the body is read; body longer or shorter than `stored_len` is `SizeMismatch` | clear |
| 7 | Clearing the mark of a non-committed row | AC-5 | Only `state = 'committed'` rows (the mark is only ever set on those) | clear |
| 8 | A staged file left by a crash | AC-3 | Never read as the blob; not removed automatically (the orphan sweeper treats `<id>.stage-*` as a foreign name: it only counts it in its "files that are not blob ids" warning). A cleanup is not part of this task | unclear: leftover space after a crash |
| 9 | `open_stored` and the scrub's activity gauge | AC-1 | Not counted in the gauge; the stream reads raw bytes, no decryption | clear |

## Docs changed

- `_docs/02_document/contracts/04_blobstore/stored-form.md`: errors made precise; mark clearing on `Installed` and
  `KeptHeld`, main server only; key lookup first; length rules; staging name and crash behaviour.
- `_docs/02_document/components/04_blobstore/description.md`: the `unavailable_at` line now says what clears it; the
  ports table lists `StoredBlobs` and `KeyringTransfer` (the latter marked not implemented yet).
