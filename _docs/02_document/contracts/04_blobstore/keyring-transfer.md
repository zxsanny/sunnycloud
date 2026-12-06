# Contract: keyring-transfer

**Component**: 04_blobstore
**Producer task**: AZ-4512 (stored-form operations and the ring transfer); port declared by AZ-4510
**Consumer tasks**: AZ-4511 (21: sealed key bundle and rotation gate), AZ-4521 (12: wiring)
**Version**: 1.0.0
**Status**: draft (frozen when AZ-4512 is accepted)
**Last Updated**: 2026-12-05

## Purpose

`KeyringTransfer` moves the master key ring to a data server (ADR-019 D11) without key bytes ever leaving 04 unsealed. It is the one exception to `MasterKeyring`'s rule "key ids only, never key material": material leaves 04 only sealed to a data server's public key. Signatures: `contracts::KeyringTransfer`, `SealedRing`, `RecipientSecret`, `KeyTransferError`.

## Shape

| Name | Role | Input -> Output | Errors |
|------|------|-----------------|--------|
| `seal_ring` | main | recipient public key (X25519, 32 bytes) -> `SealedRing` (every key with its id, the current id, the key check file) | `Unexpected` |
| `install_sealed_ring` | data | `&SealedRing, &RecipientSecret` -> `Keyring` held afterwards | `Rejected`, `KeyCheckMismatch` |

## Invariants

- Only the holder of the recipient's private key opens a `SealedRing`; a proxy that ends TLS sees nothing readable.
- The data server's own key check file is the anchor: a known key id with other material is `KeyCheckMismatch`, and nothing is replaced. New ids are added; old ids are never removed (dated database copies may still need them).
- Key files and the key check file are written atomically; an interrupted install keeps the previous set.
- New keys are loaded at the next start (the ring is loaded once per process).
- `SealedRing` and `RecipientSecret` print placeholders; `RecipientSecret` is wiped when dropped. Logs carry key ids only.

## Non-Goals

- What else the bundle carries (the takeover secrets, the replication password, the database certificate fingerprint): 21 seals those in the same bundle (`contracts/21_data_server/ports.md`).
- The rotation gate (21).
