# Contract: keyring-transfer

**Component**: 04_blobstore
**Producer task**: AZ-4538 (split from AZ-4512); port declared by AZ-4510
**Consumer tasks**: AZ-4540 (21: sealed key bundle and rotation gate, split from AZ-4511; built v2), AZ-4511 (21: the key pair at join), AZ-4521 (12: wiring)
**Version**: 2.1.0 (cumulative review of batches 167 to 170, 2026-12-07: `loaded_ring`, the ids of the ring loaded now). 2.0.0 (one seal for the whole bundle bound to data server id and version, key pair on the port: D19; reload in place: D20)
**Status**: draft (frozen when AZ-4538 is accepted)
**Last Updated**: 2026-12-07

## Purpose

`KeyringTransfer` moves the master key ring to a data server (ADR-019 D11) without key bytes ever leaving 04 unsealed. It is the one exception to `MasterKeyring`'s rule "key ids only, never key material": material leaves 04 only sealed to a data server's public key. 04 is the only component that implements the sealing suite (D19): the data server's whole bundle (the ring, the key check file and the caller's own bytes) is one seal, and the data server's key pair is made and checked through this port. Signatures: `contracts::KeyringTransfer`, `SealContext`, `SealedRing`, `RecipientSecret`, `InstalledRing`, `KeyTransferError`.

## Shape

| Name | Role | Input -> Output | Errors |
|------|------|-----------------|--------|
| `new_recipient` | data (any) | none -> `(RecipientSecret, [u8; RECIPIENT_PUBLIC_KEY_LEN])`: a 32-byte X-Wing seed from the system generator and its public key; stateless | `Unexpected` (system randomness unavailable) |
| `check_recipient` | main (enrolment) | `&[u8; RECIPIENT_PUBLIC_KEY_LEN]` -> `bool`: whether the KEM accepts the bytes as a public key (the ML-KEM-768 part passes the FIPS 203 modulus check); stateless | none |
| `loaded_ring` | main (21's rotation gate) | none -> `Option<Keyring>`: the key ids and current id of the ring loaded at this moment, never key material; `None` before a load succeeded; no I/O | none |
| `seal_ring` | main | recipient public key (1,216 bytes, X-Wing), `&SealContext { data_server_id, version }`, `extra: &[u8]` -> `SealedRing` (every key with its id, the current id, the key check file, `extra`) | `Unexpected` (ring not loaded, no key check file, a public key the KEM refuses) |
| `install_sealed_ring` | data | `&SealedRing, &RecipientSecret, &SealContext` -> `InstalledRing { keyring, extra }`: the ids now loaded in the running keyring and the caller's bytes (`Zeroizing`) | `Rejected` (also another data server id or version), `KeyCheckMismatch`, `Unexpected` (I/O, reload failure) |

## Sealing (D17, D19)

- HPKE (RFC 9180) base mode, KEM X-Wing (ML-KEM-768 + X25519, `hpke::kem::XWingRejectNonContrib`), HKDF-SHA256, ChaCha20Poly1305; crate `hpke` pinned `=0.15.2`.
- Sealed bytes: suite id `1` (one byte) || encapsulated key (1,120 bytes) || ciphertext. The suite id is the AAD; HPKE `info` is the fixed label `sunnycloud key ring transfer v2` || data server id (16 bytes) || bundle version (i64 BE). A bundle opened with another data server id or version fails the open and is `Rejected`, so a bundle cannot be replayed to another server or under another clear version.
- Plaintext (format 2): magic `SCKR`, version `2`, current id (i16 BE), key count (u16 BE), per key `id (i16 BE) || 32 key bytes`, then the key check file length (u32 BE) and the sender's key check file, then the caller's `extra` bytes to the end. Every key must verify against that key check file, else `Rejected`. Format 1 is gone (never deployed).
- `extra` is opaque to 04 (21's replication password, certificate fingerprint, takeover secrets); 21 parses it after the install returns.
- `RecipientSecret` is the 32-byte X-Wing seed; the whole private key is derived from it. `new_recipient` makes one; there is no other way to get a key pair (no free function), so 21 needs no dependency on 04 in shipped code.

## Data server key folder

- `install_sealed_ring` needs a keyring built with `MasterKeyring::with_key_folder(config, folder, ..)`; without one it is `Unexpected`.
- The folder holds `<id>.key` (32 raw bytes) per key id and `current` (decimal id), files `0600`, the folder `0700` (set by every install, also on a folder made by hand). Only the plain decimal name counts (`1.key`, not `01.key`). An install also restores the key file of a known id that is gone, from the verified ring. The anchor is the data server's own `<blob_root>/.keycheck`.
- Install order: new key files (each written to a temp file, synced, renamed, folder synced), then `.keycheck` (the commit point), then `current`. Known ids are never rewritten; nothing is removed. The first install (no `.keycheck` yet) takes every id.
- At start a keyring with a key folder loads the `<id>.key` files whose id `.keycheck` holds, so ids not named in the configuration load and a file of an unfinished install is ignored; the current id is `current`, else the highest held id. `master_key_file`, `master_key_ring` and `master_key_current` are not read. No `.keycheck` or no held key file is `FileMissing`.
- A cut before `.keycheck` loads the old set; a cut between `.keycheck` and `current` loads the new set with the previous current id (an id both sets hold); the next install writes `current`.

## Reload in place (D20)

- After `current` is written, still under the install lock, the install reloads the ring from the committed key folder with the start's loader and key check comparison (nothing written) and swaps it into the running keyring. The ids returned are the loaded ring's.
- The loaded ring is shared and swappable (`RwLock<Option<Arc<..>>>`): a reader takes the ring loaded at that moment and releases the lock at once; a poisoned lock reads as "no ring" (`KeyUnavailable`). `load_and_verify` returns a loaded ring as it is and never replaces one an install swapped in.
- A reload failure keeps the ring that was loaded and is `Unexpected`; the committed files stay on disk, so 21 confirms nothing and retries.
- A data server whose start found no key check (`FileMissing`) gets its first ring from the reload of its first install.

## Invariants

- Only the holder of the recipient's private key opens a `SealedRing`; a proxy that ends TLS sees nothing readable.
- The data server's own key check file is the anchor: a known key id with other material, or a ring that shares no id with it, is `KeyCheckMismatch`, and nothing is replaced. New ids are added; old ids are never removed (dated database copies may still need them).
- Key files and the key check file are written atomically; an interrupted install keeps the previous set.
- New keys are served as soon as `install_sealed_ring` returns `Ok`: the returned ids are the ids the running keyring holds (D20).
- `SealedRing` and `RecipientSecret` print placeholders; `RecipientSecret` is wiped when dropped. `InstalledRing` prints the key ids and a placeholder for `extra`, which is wiped when dropped. Logs carry no key material: the log schema has no key id field, so the lines (`sealed key ring installed`, `installed key ring loaded`, `sealed key ring rejected`, `sealed key ring does not match the key check`, `key ring reload after the install failed`) carry none.

## Non-Goals

- What `extra` holds and how it is encoded (the takeover secrets, the replication password, the database certificate fingerprint): 21 owns that (`contracts/21_data_server/ports.md`); 04 seals it with the ring and returns it.
- The rotation gate (21).
