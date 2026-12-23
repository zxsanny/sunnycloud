# Contract: vault_format — vault header, file envelope and chunk stream bytes [v1.2]

**Component**: 19_vault_core (crate `vault-core` owns the layout; 20 and the tree store it as opaque bytes)
**Producer task**: E-29/c06 — `_docs/02_tasks/todo/B13-25_vault_header_format.md` (vault header, bounds); contributor: E-29/c08 (`B13-27`, file header, wrapped file key, chunk stream, JSON form); frozen by E-29/c01 (`B13-20`); envelope size agreed by E-29/c03 (`B13-22`); keys assigned at Step 4
**Consumer tasks**: E-30/c01 (header cap default, B11-16), E-30/c02..c06 (opaque header storage and routes), E-13 owner (bound of `revisions.client_meta`, through E-29/c03), E-26/n01 (web vault page), E-29/c12 (vector oracle), E-29/c13 (fuzz targets), the external reviewer (E-29/c15)
**Version**: 3.0.0
**Status**: frozen for implementation as `format_version` 1 (owner decisions D48 to D52, 2026-12-15, and D53 and D54, 2026-12-16). The external review runs on the built code and may still change it before v1.2 ships; until then no vault exists, so a change needs no new `format_version`. After v1.2 every change does. Names have a version of their own: 2 since 2026-12-23 (owner decision D73)
**Last Updated**: 2026-12-23

## Purpose

The server stores the vault header (20) and each revision's wrapped file key (`revisions.client_meta`, 02) without parsing them, and the reviewer and the independent vector oracle must rebuild every byte from a written description. This file is that description. 19 owns it; 20 and 02 only need its sizes.

Sources: `components/19_vault_core/description.md` §3 (construction), §11; `components/19_vault_core/tests.md` IT-19-1, IT-19-4, IT-19-5, IT-19-7, IT-19-8, IT-19-11; `restrictions.md` RESTRICT-23; `data_model.md` (`revisions.client_meta`).

## Shape

### Conventions

Integers are unsigned and big-endian. Every layout has a fixed length and no padding between fields. `"text"` in a formula is its ASCII bytes without a terminator; `||` joins bytes. `derive_key(context, material)` is BLAKE3 in its key-derivation mode, `keyed(key, message)` is BLAKE3 in its keyed mode, both with 32 bytes of output. "Seal" is XChaCha20-Poly1305 with a random 24-byte nonce, stored as nonce, ciphertext, 16-byte tag.

### Vault header (stored by 20 as opaque bytes): 557 bytes

| Offset | Field | Width | Protected by | Rule |
|---|---|---|---|---|
| 0 | `format_version` | 1 byte | seal | known versions only (1 for this contract); others `UnknownVersion` |
| 1 | `generation` | u64 | seal | starts at 1; every change of the header adds 1; never wraps (`GenerationExhausted`) |
| 9 | `vault_id` | 16 bytes | both wraps, commitment, seal | random, made by `create_vault`; not the server's vault id, which the server makes only after it has the header |
| 25 | `m_cost` | u32, KiB | passphrase key, seal | 65,536 (64 MiB) to the cap of the platform that opens it: native 524,288 (512 MiB); WASM and mobile 131,072 (128 MiB). A vault is created or rewrapped with at most 131,072 on every platform, native included, so every client can open it (owner decision D48, 2026-12-15) |
| 29 | `t_cost` | u32 | passphrase key, seal | 3 to 10 |
| 33 | `p_cost` | u32 | passphrase key, seal | exactly 1 |
| 37 | `salt` | 16 bytes | passphrase key, seal | random, new at every passphrase change |
| 53 | passphrase wrap | 24 + 32 + 16 bytes | its own tag, seal | the vault key sealed under the Argon2id key |
| 125 | recovery wrap | 24 + 32 + 16 bytes | its own tag, seal | the vault key sealed under the recovery wrapping key |
| 197 | vault name | 24 + 256 + 16 bytes | its own tag, seal | 1 length byte, the name in UTF-8 (at most 255 bytes), zeros up to 256; length 0 = no name |
| 493 | key commitment | 32 bytes | checked after the unwrap | `keyed(vault_key, "sunnycloud vault commit v1" || vault_id)` |
| 525 | header seal | 32 bytes | checked after the commitment | `keyed(seal_key, bytes 0 to 524)` |

Keys and associated data:

| Name | Formula |
|---|---|
| passphrase key | Argon2id v0x13 over the prepared passphrase (below) and `salt`, with the three costs, no secret and no associated data, 32 bytes |
| recovery wrapping key | `derive_key("sunnycloud vault recovery wrap v1", recovery_key)` |
| seal key | `derive_key("sunnycloud vault header seal v1", vault_key)` |
| name key | `derive_key("sunnycloud vault header name v1", vault_key)` |
| associated data of both wraps | `"sunnycloud vault key wrap v1" || vault_id` |
| associated data of the name | `"sunnycloud vault header name v1" || vault_id` |

The wraps bind only the vault id, because a new passphrase changes the other fields while the recovery key, shown once and kept nowhere, must go on opening the same recovery wrap. The seal covers every byte instead (owner decision D49). The header carries no chunk size: each file states its own.

Opening checks, in this order: not empty (`HeaderMalformed`), `format_version` (`UnknownVersion`), length 557 (`HeaderMalformed`), cost bounds (`ParamsOutOfBounds{field}`), the known vault record when the device has one (`NotTheKnownVault`, `HeaderRolledBack`); only then the recovery key text when one is used (`RecoveryKeyInvalid`), the key derivation and the unwrap (`WrongPassphraseOrTampered`), the commitment (`KeyCommitmentMismatch`), the seal (`HeaderAuthFailed`) and the name (`HeaderMalformed` when a correctly sealed name breaks its own rules).

A change (`rewrap_header`) reads the current header, checks it against what the open vault was opened with and against the known vault record, then commitment and seal with the open vault's key, replaces `generation`, the costs, `salt` and the passphrase wrap, keeps every other byte, and computes the seal again. A later change of the name would work the same way, without the passphrase.

A new recovery key (`new_recovery_key`) checks the header the same way, and also that the present passphrase opens it to the open vault's key; it replaces `generation` and the recovery wrap, keeps every other byte, and computes the seal again. The old recovery key opens no header from then on, but still opens the older headers: a device that has seen the new header refuses those by their generation; one that never has does not.

Order of the random bytes in `create_vault`: `vault_id` 16, vault key 32, recovery key 32, `salt` 16, then the nonces of the passphrase wrap, the recovery wrap and the name, 24 each. In `rewrap_header`: `salt` 16, nonce 24. In `new_recovery_key`: recovery key 32, nonce 24. In `begin_encrypt`: file key 32, nonce prefix 19, nonce of the wrapped key 24.

### Known vault record (owner decision D53)

What a device keeps of a vault it has opened: 56 bytes, public data, never sent to the server.

| Offset | Field | Width |
|---|---|---|
| 0 | `vault_id` | 16 bytes |
| 16 | `generation` | u64 |
| 24 | seal of that header | 32 bytes |

A header is refused when its `vault_id` differs (`NotTheKnownVault`), when its `generation` is lower (`HeaderRolledBack{seen, pinned}`), or when its `generation` is equal and its seal differs (`NotTheKnownVault`: somebody answered one passphrase change with two headers). A record of another length is `NotTheKnownVault`, never "no record". The checks run before any key derivation.

### Recovery key text (owner decision D51)

| Rule | Value |
|---|---|
| Checksum | the first 3 bytes of `keyed(recovery_key, "sunnycloud vault recovery check v1")` |
| Encoding | recovery key and checksum, 35 bytes = 280 bits = 56 symbols of 5 bits, most significant bit first, no padding; alphabet `0123456789ABCDEFGHJKMNPQRSTVWXYZ` (Crockford base32: no I, L, O, U) |
| Shown as | 14 groups of 4 joined by `-`, 69 characters. The key `00 01 02 … 1f` is `000G-40R4-0M30-E209-185G-R38E-1W81-24GK-2GAH-C5RR-34D1-P70X-3RFJ-2DYM` |
| Read as | every character that is not an ASCII letter or digit is dropped; letters count as upper case; O reads as 0, I and L as 1; then exactly 56 symbols of the alphabet (U and everything else is refused) and a checksum that matches, compared in constant time; else `RecoveryKeyInvalid` |

The wrapping key comes from the 32 decoded bytes, never from the text. A wrong key passes the checksum once in 2^24, and then fails at the unwrap.

### Prepared passphrase (owner decision D52)

Every space character of Unicode category Zs becomes U+0020; spaces, tabs, line feeds and carriage returns at both ends are removed; the rest is put into Unicode NFC. Length check, strength check and Argon2id use the UTF-8 bytes of the result. Upper and lower case stay different.

The Unicode tables are those of Unicode 18.0 (`icu_normalizer_data` 2.4.0) and are part of format version 1. Unicode never changes the NFC form of a character that is already assigned, but a character assigned after 18.0 could get another form from newer tables, and a vault whose passphrase has one would then open only with its recovery key. Newer tables therefore need a new format version, or a check that prepares such characters as before.

### File envelope (per revision; stored in `revisions.client_meta`)

| Part | Content | Rule |
|---|---|---|
| file header, 48 bytes | `format_version` 1 byte, `file_id` 16 bytes, `chunk_size` u32, `plaintext_len` u64, random nonce prefix 19 bytes | `chunk_size` 64 KiB to 4 MiB; at most 2^32 chunks. A writer also keeps `plaintext_len` to the caller's `max_file_bytes`; a reader has no such limit. New files use 1 MiB chunks, a constant of the crate |
| wrapped file key | 24-byte nonce + 32-byte ciphertext + 16-byte tag | XChaCha20-Poly1305 under the vault key; AAD = `vault_id || file_id || format_version`, `file_id` being the id the caller expects; a fresh random file key per revision |
| JSON form | `{"vault_envelope":"<base64url of file header || wrapped file key>"}`: one string, the two parts concatenated in that order, base64url without padding (RFC 4648 §5); the split point between the parts is fixed by `format_version` inside the bytes, not by the JSON. Every top-level key starting `vault_` is reserved for 19; a vault revision carries no other key (owner decision D9, 2026-11-29, AZ-4006) | constant length: 120 bytes (48 + 72), so 181 bytes as sent and 182 as stored; stored = the `jsonb` text that the `client_meta` CHECK of 4,096 bytes measures. The server returns that normalised text (spaces after `:` and `,`, keys reordered), so readers accept any JSON white space between the parts: the envelope bytes round-trip, the JSON text does not. base64url needs no JSON escape, so a value with one is refused, like any other key beside this one. A vault revision never carries a camera-backup key (`device`, `asset_id`, the link to the original). Record: `_docs/03_implementation/spikes/AZ-4006_envelope_client_meta.md` |

Checks of a reader, in this order, before any content is decrypted: the JSON form (`HeaderMalformed`); `format_version` (`UnknownVersion`); a length of 120 bytes (`HeaderMalformed`); `chunk_size` (`ParamsOutOfBounds{chunk_size}`); the number of chunks (`TooLarge`); the `file_id` of the header equals the expected one, and the wrapped key opens under it (both `WrappedKeyRejected`). Until the last chunk is decrypted, `plaintext_len` is only the server's word: a client must not reserve memory or disk space by it.

### File id (owner decision D50)

16 random bytes that the client makes when a file is first added to the vault. It stays the same for every later revision, rename and move; a file added or copied as new gets a new one. It is kept twice: inside the encrypted file name, which is where a client learns which id to expect, and in the file header, where it rescues the content when a name is lost. A client never takes the expected id from the file header: the server could then swap two whole files unnoticed. The server's node id cannot be used: a new file has none, and a conflict copy or a restore gets another one. A conflict copy keeps the id of its file.

### Encrypted names (owner decisions D54 and D73)

What a client sends to the server as the name of a file or folder in a vault: always 1,444 characters, base64url without padding (RFC 4648 §5) of these 1,083 bytes. This is version 2 of the names, the only one that is written.

| Offset | Field | Width | Rule |
|---|---|---|---|
| 0 | version of the name | 1 byte | 2 |
| 1 | nonce | 24 bytes | random at every sealing, so the same name never looks the same twice |
| 25 | sealed content | 1,042 bytes | `file_id` 16 bytes (zeros for a folder), length of the name in bytes 2 bytes, the name in UTF-8, zeros up to 1,024 |
| 1067 | tag | 16 bytes | |

A name has at most 256 characters: Unicode scalar values, counted after NFC; more is `TooLarge{256}`. It is sealed as it was typed. Only when that takes more than 1,024 bytes, which a name typed in pieces (a letter and its accents apart) can, its NFC spelling is sealed instead; 256 characters of NFC always fit.

**Version 1** (written until 2026-12-23, read for good): 216 characters of 162 bytes. The first byte is 1; the length of the name takes 1 byte; the name has at most 104 bytes, with zeros up to 104, so the sealed content has 121 bytes and the tag is at 146; the key context is `"sunnycloud vault names v1"`. Everything else is the same. A name of version 1 becomes one of version 2 when the entry is renamed. A client from before version 2 shows a name of version 2 as unreadable.

The key is `derive_key("sunnycloud vault names v2", vault_key)`. The associated data is `"file name" || vault_id` for a file and `"folder name" || vault_id` for a folder. The parent folder is not bound: a move needs no new name, and a server that swaps the names of two folders or sends an old name is not noticed (R35).

The server puts up to 39 bytes after a name when it makes a conflict copy (` (conflict copy 2026-11-05 14-30) (999)` is 39) and never changes the sealed name itself (`sc_names.md`). A listed name of 1,444 bytes or more is of version 2, a shorter one of version 1, which has at most 255 with its suffix. A reader takes the first 1,444 or 216 characters as the sealed name and gives back the rest apart, as the server's suffix. The suffix is not proven: an app shows it as text and never takes an extension from it.

Checks of a reader, in this order: at least 216 bytes, and the sealed part is base64url (`NameRejected`); the version is the one of that length (`UnknownVersion`; `NameRejected` when it is the other known one); the tag under the key of this vault and the kind of the entry (`NameRejected`); a length within the room for the name, zeros after the name, UTF-8 (`NameRejected`). One random value is drawn: the nonce, 24 bytes.

### Chunk stream (the uploaded ciphertext)

| Rule | Value |
|---|---|
| Construction | XChaCha20-Poly1305 STREAM, BE32 counter (`aead-stream =0.6.0`), nonce = 19-byte prefix, 4-byte big-endian counter that starts at 0, 1-byte flag: 1 on the last chunk, 0 on every other |
| Number of chunks | `max(1, ceil(plaintext_len / chunk_size))`: content that fills its last chunk is followed by no empty one |
| Chunk AAD | `vault_id || file_id || format_version || chunk_size || plaintext_len` |
| Lengths | every chunk but the last holds exactly `chunk_size` plaintext bytes; each ciphertext chunk = plaintext + 16-byte tag; an empty file is one final chunk holding only the tag |
| End | the last chunk carries the final flag; the declared `plaintext_len` must match |

## Invariants

- Changing any byte of the vault header makes `unlock` and `unlock_with_recovery` fail (0 of 10,000 fuzzed mutations accepted, AC-61); bound fields fail with `ParamsOutOfBounds{field}` before any Argon2 work.
- A wrapped file key or ciphertext moved to another file id or another vault fails at unwrap or at chunk 0 (1,000 of 1,000 swaps, AC-60); the parent folder is not bound, so a move inside one vault still opens.
- Ciphertext length is a pure function of `plaintext_len` and `chunk_size`.
- The server never parses, alters or derives anything from these bytes (20 §1).
- Every change of these bytes after v1.2 has shipped bumps `format_version` and regenerates the vector file through a reviewed commit (IT-19-1).

## Non-Goals

- Not covered: the API of the crate (`vault_core_api.md`); the HTTP wire encoding of the header (20 open point 1).
- Not covered: share-link keys (not in v1.2).

## Versioning Rules

- **Breaking**: any byte-level change; it is a new `format_version`, and readers keep accepting only the versions they know.
- **Non-breaking**: none (the layout has no optional fields).

## Test Cases

| Case | Input | Expected | Notes |
|---|---|---|---|
| header-offsets | every byte of a generation-1 header xor 0x01, xor 0xFF, set to 0x00 (where that changes it) | 0 accepted; bound fields typed, others authentication failures | IT-19-4 |
| bounds-table | m 63/64/128/129/512/513 MiB, t 2/3/10/11, p 0/1/2, salt 15/17 bytes, version 0/2/255 | to open: 64 and 128 MiB everywhere, 129 and 512 MiB only native; to create or rewrap: 64 and 128 MiB only, on every platform; t 3 and 10, p 1, 16-byte salt and version 1 accepted | IT-19-5, FT-N-16 |
| envelope-json | serialise and parse 1,000 envelopes | byte-equal round trip, constant length | IT-19-7 |
| empty-file | 0-byte plaintext | one final chunk of 16 bytes | IT-19-2 |
| names | names in several scripts, at the limit and typed in pieces; each of 1,444 characters changed; names of version 1; another vault, the other kind, plain names; copies of copies with device names that hold a dot | round trip with the file id; every change refused; every copy still opens | AZ-4659 |
| oracle | the independent Python oracle builds headers, envelopes and streams from this file alone | equal to the crate's bytes | IT-19-1 |

## Open points

1. If the review rejects `aead-stream`, libsodium `secretstream` replaces the chunk stream (R23).
2. Decided 2026-12-15 (D49): field order, byte order, length, the vault name's place; D51: the recovery key text; D50: `file_id`; D48: the memory caps. Decided 2026-11-29 (D9): the JSON form of the envelope. Cards: `_docs/02_task_plans/vault-format-v1/decisions.md`, `_docs/02_task_plans/az-4005-vault-memory-limits/decisions.md`.
9. Decided 2026-12-16 (D54): Encrypted names. Before: the bytes of an encrypted file or folder name (names are ciphertext: owner, 2026-11-11, 20 `description.md` section 10). It must carry the `file_id`, survive the server's name rules (NFC, case folding, 255 bytes) and the suffix of a conflict copy. Settled by AZ-4659, before the vault pages (AZ-3954, AZ-4026).

## Change Log

| Version | Date | Change | Author |
|---|---|---|---|
| 1.0.0 | 2026-11-04 | Initial contract | decompose Step 2 (B13) |
| 1.1.0 | 2026-11-28 | Two candidate JSON forms of the file envelope with their constant lengths, the bound check and the `client_meta` key rule (open point 4 narrowed, not closed: owner decision D9); open point 8 (`file_id` undefined); no byte of the layout frozen | AZ-4006 (batch 142) |
| 1.2.0 | 2026-11-29 | The JSON form of the file envelope decided: one string `vault_envelope`, `vault_` keys reserved (owner decision D9); open point 4 decided for the form and the bound, the constant length still frozen with E-29/c01 and point 8 | AZ-4006 |
| 1.3.0 | 2026-12-15 | Argon2 memory caps decided: WASM and mobile 128 MiB, creation and rewrap at most 128 MiB on every platform, native opens up to 512 MiB (owner decision D48); open point 5 closed | AZ-4005 |
| 2.0.0 | 2026-12-15 | Frozen for implementation: vault header of 557 bytes with one seal under a key derived from the vault key, wraps bound to the vault id only, a client-made `vault_id`, the encrypted vault name, no chunk size (D49); `file_id` defined, envelope 120 bytes (D50); recovery key text (D51); prepared passphrase (D52); opening order and the order of random bytes written down | AZ-4009 |
| 2.1.0 | 2026-12-15 | No byte changed. Said outright what two implementations could have read differently: the number of chunks, where the counter starts, the values of the flag, the checks of an envelope and their order, escapes in the JSON value, the order of the random bytes of a file | AZ-4011 |
| 2.2.0 | 2026-12-16 | Encrypted names of files and folders: 162 bytes, 216 characters, names of at most 104 bytes (owner decision D54); Open point 9 closed. No byte of the header, the envelope or the stream changed | AZ-4659 |
| 2.3.0 | 2026-12-16 | Known vault record: 56 bytes that a device keeps, in place of the bare counter (owner decision D53). No byte that the server stores changed | AZ-4013, AZ-4014 |
| 2.4.0 | 2026-12-19 | A new recovery key: a header change that replaces the recovery wrap and the generation, with its order of random bytes. No layout changed | AZ-4706 |
| 3.0.0 | 2026-12-23 | Names of version 2: 1,083 bytes, 1,444 characters, names of at most 256 characters (owner decision D73); names of version 1 are read, not written. No byte of the header, the envelope or the stream changed | AZ-4779 |
