# Contract: vault_format — vault header, file envelope and chunk stream bytes [v1.2]

**Component**: 19_vault_core (crate `vault-core` owns the layout; 20 and the tree store it as opaque bytes)
**Producer task**: E-29/c06 — `_docs/02_tasks/todo/B13-25_vault_header_format.md` (vault header, bounds); contributor: E-29/c08 (`B13-27`, file header, wrapped file key, chunk stream, JSON form); frozen by E-29/c01 (`B13-20`); envelope size agreed by E-29/c03 (`B13-22`); keys assigned at Step 4
**Consumer tasks**: E-30/c01 (header cap default, B11-16), E-30/c02..c06 (opaque header storage and routes), E-13 owner (bound of `revisions.client_meta`, through E-29/c03), E-26/n01 (web vault page), E-29/c12 (vector oracle), E-29/c13 (fuzz targets), the external reviewer (E-29/c15)
**Version**: 1.3.0
**Status**: draft (proposal for the external review; frozen only by E-29/c01; any later change bumps `format_version`)
**Last Updated**: 2026-12-15

## Purpose

The server stores the vault header (20) and each revision's wrapped file key (`revisions.client_meta`, 02) without parsing them, and the reviewer and the independent vector oracle must rebuild every byte from a written description. This file is that description. 19 owns it; 20 and 02 only need its sizes.

Sources: `components/19_vault_core/description.md` §3 (construction), §11; `components/19_vault_core/tests.md` IT-19-1, IT-19-4, IT-19-5, IT-19-7, IT-19-8, IT-19-11; `restrictions.md` RESTRICT-23; `data_model.md` (`revisions.client_meta`).

## Shape

### Vault header (stored by 20 as opaque bytes)

| Field | Width (proposal) | Authenticated | Rule |
|---|---|---|---|
| `format_version` | 1 byte | yes (AAD) | known versions only (1 for this contract); others `UnknownVersion` |
| `generation` | u64 | yes (AAD) | starts at 1; `rewrap_header` adds 1; never wraps |
| `vault_id` | 16 bytes (UUID) | yes (AAD) | the vault id of 20; part of the key-commitment input |
| `m_cost` | u32, KiB | yes (AAD) | 65,536 (64 MiB) to the cap of the platform that opens it: native 524,288 (512 MiB); WASM and mobile 131,072 (128 MiB). A vault is created or rewrapped with at most 131,072 on every platform, native included, so every client can open it (owner decision D48, 2026-12-15) |
| `t_cost` | u32 | yes (AAD) | 3 to 10 |
| `p_cost` | u32 | yes (AAD) | exactly 1 |
| `salt` | 16 bytes | yes (AAD) | random; any other length is malformed |
| wrapped vault key (passphrase) | 24-byte nonce + 32-byte ciphertext + 16-byte tag | is the AEAD output | XChaCha20-Poly1305 under the Argon2id KEK; AAD = every field above |
| wrapped vault key (recovery) | 24 + 32 + 16 bytes | is the AEAD output | XChaCha20-Poly1305 under a key derived from the recovery key (no Argon2); same AAD |
| key commitment | 32 bytes | checked after unwrap | keyed BLAKE3 under the vault key of `"sunnycloud vault commit v1" || vault_id` |

Proposal length with these widths: 229 bytes. Field order, byte order and the exact length are frozen by E-29/c01 and feed 20's `max_vault_header_bytes` (E-30/c01).

### Recovery key display

256-bit random value shown once as grouped base32 with a checksum; group length, checksum algorithm and case rule: Open point 2.

### File envelope (per revision; stored in `revisions.client_meta`)

| Part | Content | Rule |
|---|---|---|
| file header | `format_version`, `chunk_size`, `plaintext_len`, 19-byte random nonce prefix | `chunk_size` 64 KiB to 4 MiB; `plaintext_len` at most the caller's `max_file_bytes` |
| wrapped file key | 24-byte nonce + 32-byte ciphertext + 16-byte tag | XChaCha20-Poly1305 under the vault key; AAD = `vault_id || file_id || format_version`; a fresh random file key per revision |
| JSON form | `{"vault_envelope":"<base64url of file header || wrapped file key>"}`: one string, the two parts concatenated in that order, base64url without padding (RFC 4648 §5); the split point between the parts is fixed by `format_version` inside the bytes, not by the JSON. Every top-level key starting `vault_` is reserved for 19; a vault revision carries no other key (owner decision D9, 2026-11-29, AZ-4006) | constant length: with a 1-byte `format_version`, a `u32` `chunk_size` and a `u64` `plaintext_len` (32 + 72 bytes) 160 bytes as sent and 161 as stored (182 stored if point 8 adds a 16-byte `file_id` to the bytes); stored = the `jsonb` text that the `client_meta` CHECK of 4,096 bytes measures. The server returns that normalised text (spaces after `:` and `,`, keys reordered), so readers parse the JSON: the envelope bytes round-trip, the JSON text does not. A vault revision never carries a camera-backup key (`device`, `asset_id`, the link to the original). Record: `_docs/03_implementation/spikes/AZ-4006_envelope_client_meta.md` |

### Chunk stream (the uploaded ciphertext)

| Rule | Value |
|---|---|
| Construction | XChaCha20-Poly1305 STREAM, BE32 counter (`aead-stream =0.6.0`), nonce = 19-byte prefix, 4-byte big-endian counter, 1-byte last-chunk flag |
| Chunk AAD | `vault_id || file_id || format_version || chunk_size || plaintext_len` |
| Lengths | every chunk but the last holds exactly `chunk_size` plaintext bytes; each ciphertext chunk = plaintext + 16-byte tag; an empty file is one final chunk holding only the tag |
| End | the last chunk carries the final flag; the declared `plaintext_len` must match |

## Invariants

- Changing any byte of the vault header makes `unlock` fail (0 of 10,000 fuzzed mutations accepted, AC-61); bound fields fail with `ParamsOutOfBounds{field}` before any Argon2 work.
- A wrapped file key or ciphertext moved to another file id or another vault fails at unwrap or at chunk 0 (1,000 of 1,000 swaps, AC-60); the parent folder is not bound, so a move inside one vault still opens.
- Ciphertext length is a pure function of `plaintext_len` and `chunk_size`.
- The server never parses, alters or derives anything from these bytes (20 §1).
- Every change to this file after the freeze bumps `format_version` and regenerates the vector file through a reviewed commit (IT-19-1).

## Non-Goals

- Not covered: the API of the crate (`vault_core_api.md`); the HTTP wire encoding of the header (20 open point 1).
- Not covered: name encryption (data model A6, undecided); share-link keys (not in v1.2).

## Versioning Rules

- **Breaking**: any byte-level change; it is a new `format_version`, and readers keep accepting only the versions they know.
- **Non-breaking**: none (the layout has no optional fields).

## Test Cases

| Case | Input | Expected | Notes |
|---|---|---|---|
| header-offsets | every byte of a generation-1 header xor 0x01, xor 0xFF, set to 0x00 | 0 accepted; bound fields typed, others authentication failures | IT-19-4 |
| bounds-table | m 63/64/128/129/512/513 MiB, t 2/3/10/11, p 0/1/2, salt 15/17 bytes, version 0/2/255 | to open: 64 and 128 MiB everywhere, 129 and 512 MiB only native; to create or rewrap: 64 and 128 MiB only, on every platform; t 3 and 10, p 1, 16-byte salt and version 1 accepted | IT-19-5, FT-N-16 |
| envelope-json | serialise and parse 1,000 envelopes | byte-equal round trip, constant length | IT-19-7 |
| empty-file | 0-byte plaintext | one final chunk of 16 bytes | IT-19-2 |
| oracle | the independent Python oracle builds headers, envelopes and streams from this file alone | equal to the crate's bytes | IT-19-1 |

## Open points

1. Field order, byte order and the exact header length are a proposal until E-29/c01 freezes them with the reviewer.
2. Recovery-key display: group length, checksum algorithm and case rule.
3. Whether the vault header also carries a chunk size (IT-19-5, FT-N-16 bound it as a header field; 19 §3 lists it only in the file header).
4. The JSON field names and encoding of the envelope in `client_meta`, and the CHECK bound that must hold them (IT-19-7; E-29/c03 with the E-13 owner). Decided 2026-11-29 (owner decision D9, AZ-4006): one string `vault_envelope`, base64url without padding, the `vault_` key prefix reserved for 19; the existing bound of 4,096 bytes stays (161 bytes stored today, 182 with a `file_id`; no migration), and the rule is written next to the bound in `data_model.md` (`revisions.client_meta`). The constant length is final when E-29/c01 freezes the widths of `chunk_size` and `plaintext_len` and point 8.
5. Decided 2026-12-15 (owner decision D48, AZ-4005): WASM and mobile open at most 128 MiB, and no platform creates or rewraps above 128 MiB. The iPhone unlock time is not proven; it is checked before v1.2 ships.
6. If the review rejects `aead-stream`, libsodium `secretstream` replaces the chunk stream and `format_version` changes (R23).
7. The vault's own name is an encrypted field of the header (decided 2026-11-11 with the encrypted-names answer, AZ-3913): nonce 24 bytes, name up to 255 bytes, tag 16 bytes; whether it is an AAD-covered field or a separate AEAD value, and its position in the field order, are frozen by E-29/c01 with the reviewer. `max_vault_header_bytes` (default 1024, `20_vault_service`) leaves room for it.
8. `file_id` is bound by the wrapped-key AAD and the chunk AAD but defined nowhere (found by AZ-4006, 2026-11-28). If it is the server's node id, a new file has none before its commit and a server-made conflict copy gets another one; if it is an id the client chooses, it has to be stored with the revision, most likely inside the envelope bytes (+16 bytes: 120 bytes, 182 bytes stored in form (2) or 204 in form (1), still far inside the bound). Frozen by E-29/c01 with the reviewer; it changes the envelope length of point 4.

Owners and dates of the open points (AZ-4004, draft): points 1 to 3, 7 and 8 are frozen by E-29/c01 together with the reviewer; point 4 by E-29/c03 with the E-13 owner; point 5 is decided (D48); point 6 by the review outcome. The review runs after the freeze of points 1 to 3 and 7 and after E-29/c03, c04 and c06 are implemented (owner, 2026-11-12); calendar dates are set when a reviewer is booked. Until a point is frozen no implementation task treats it as decided.

## Change Log

| Version | Date | Change | Author |
|---|---|---|---|
| 1.0.0 | 2026-11-04 | Initial contract | decompose Step 2 (B13) |
| 1.1.0 | 2026-11-28 | Two candidate JSON forms of the file envelope with their constant lengths, the bound check and the `client_meta` key rule (open point 4 narrowed, not closed: owner decision D9); open point 8 (`file_id` undefined); no byte of the layout frozen | AZ-4006 (batch 142) |
| 1.2.0 | 2026-11-29 | The JSON form of the file envelope decided: one string `vault_envelope`, `vault_` keys reserved (owner decision D9); open point 4 decided for the form and the bound, the constant length still frozen with E-29/c01 and point 8 | AZ-4006 |
| 1.3.0 | 2026-12-15 | Argon2 memory caps decided: WASM and mobile 128 MiB, creation and rewrap at most 128 MiB on every platform, native opens up to 512 MiB (owner decision D48); open point 5 closed | AZ-4005 |
