# Contract: keyring-transfer

**Component**: 04_blobstore
**Producer task**: AZ-4538 (split from AZ-4512); port declared by AZ-4510
**Consumer tasks**: AZ-4511 (21: sealed key bundle and rotation gate), AZ-4521 (12: wiring)
**Version**: 1.1.0 (public key 1,216 bytes, D17)
**Status**: draft (frozen when AZ-4538 is accepted)
**Last Updated**: 2026-12-06

## Purpose

`KeyringTransfer` moves the master key ring to a data server (ADR-019 D11) without key bytes ever leaving 04 unsealed. It is the one exception to `MasterKeyring`'s rule "key ids only, never key material": material leaves 04 only sealed to a data server's public key. Signatures: `contracts::KeyringTransfer`, `SealedRing`, `RecipientSecret`, `KeyTransferError`.

## Shape

| Name | Role | Input -> Output | Errors |
|------|------|-----------------|--------|
| `seal_ring` | main | recipient public key (`[u8; RECIPIENT_PUBLIC_KEY_LEN]`, 1,216 bytes, X-Wing) -> `SealedRing` (every key with its id, the current id, the key check file) | `Unexpected` (ring not loaded, no key check file, a public key the KEM refuses) |
| `install_sealed_ring` | data | `&SealedRing, &RecipientSecret` -> `Keyring` held afterwards | `Rejected`, `KeyCheckMismatch` |

## Sealing (D17)

- HPKE (RFC 9180) base mode, KEM X-Wing (ML-KEM-768 + X25519, `hpke::kem::XWingRejectNonContrib`), HKDF-SHA256, ChaCha20Poly1305; crate `hpke` pinned `=0.15.2`.
- Sealed bytes: suite id `1` (one byte) || encapsulated key (1,120 bytes) || ciphertext. The suite id is the AAD; HPKE `info` is the fixed label `sunnycloud key ring transfer v1` (nothing secret, no server id or version: 21's bundle binds those, AZ-4511).
- Plaintext: magic `SCKR`, version `1`, current id (i16 BE), key count (u16 BE), per key `id (i16 BE) || 32 key bytes`, then the sender's key check file. Every key must verify against that key check file, else `Rejected`.
- `RecipientSecret` is the 32-byte X-Wing seed; the whole private key is derived from it. `generate_recipient_key_pair()` (04, not a port) makes a seed from the system generator and its public key.

## Data server key folder

- `install_sealed_ring` needs a keyring built with `MasterKeyring::with_key_folder(config, folder, ..)`; without one it is `Unexpected`.
- The folder holds `<id>.key` (32 raw bytes) per key id and `current` (decimal id), files `0600`, the folder `0700` when the install creates it. The anchor is the data server's own `<blob_root>/.keycheck`.
- Install order: new key files (each written to a temp file, synced, renamed, folder synced), then `.keycheck` (the commit point), then `current`. Known ids are never rewritten; nothing is removed. The first install (no `.keycheck` yet) takes every id.
- At start a keyring with a key folder loads the `<id>.key` files whose id `.keycheck` holds, so ids not named in the configuration load and a file of an unfinished install is ignored; the current id is `current`, else the highest held id. `master_key_file`, `master_key_ring` and `master_key_current` are not read. No `.keycheck` or no held key file is `FileMissing`.
- A cut before `.keycheck` loads the old set; a cut between `.keycheck` and `current` loads the new set with the previous current id (an id both sets hold); the next install writes `current`.

## Invariants

- Only the holder of the recipient's private key opens a `SealedRing`; a proxy that ends TLS sees nothing readable.
- The data server's own key check file is the anchor: a known key id with other material, or a ring that shares no id with it, is `KeyCheckMismatch`, and nothing is replaced. New ids are added; old ids are never removed (dated database copies may still need them).
- Key files and the key check file are written atomically; an interrupted install keeps the previous set.
- New keys are loaded at the next start (the ring is loaded once per process).
- `SealedRing` and `RecipientSecret` print placeholders; `RecipientSecret` is wiped when dropped. Logs carry no key material: the log schema has no key id field, so the lines (`sealed key ring installed`, `sealed key ring rejected`, `sealed key ring does not match the key check`) carry none.

## Non-Goals

- What else the bundle carries (the takeover secrets, the replication password, the database certificate fingerprint): 21 seals those in the same bundle (`contracts/21_data_server/ports.md`).
- The rotation gate (21).
