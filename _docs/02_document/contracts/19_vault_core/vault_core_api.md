# Contract: vault_core_api — `vault-core` operations, types, errors and the WASM and UniFFI forms [v1.2]

**Component**: 19_vault_core (crate `vault-core`; native, WebAssembly and UniFFI builds)
**Producer task**: E-29/c04 — AZ-4007 (`_docs/02_tasks/todo/AZ-4007_vault_core_skeleton.md`; `RandomSource`, `VaultError`, constants, build targets); contributors: E-29/c05 (`B13-24`, passphrase policy), E-29/c07 (`B13-26`, create, unlock, rewrap), E-29/c08 (`B13-27`, file encryption), E-29/c09 (`B13-28`, lock and handle rules), E-29/c10 (`B13-29`, WASM exports), E-29/c11 (`B13-30`, UniFFI surface); keys assigned at Step 4
**Consumer tasks**: E-26/n01 (web vault page, written by batch B12; WASM in a module Web Worker), E-29/c12, c13, c14, c15; pipeline AZ-3675; mobile vault callers in 17/18 are not planned (flagged on E-29/c11 and AZ-3675)
**Version**: 5.0.0
**Status**: draft (the construction is a proposal for the external review; frozen by E-29/c01, changed only by a reviewed format bump)
**Last Updated**: 2026-12-19

## Purpose

The one client-side vault cryptography library (ADR-007, ADR-001, RESTRICT-23). The web vault page calls it through WASM; mobile hosts would call it through UniFFI inside the same library as 13. The server never links it. Callers read this file for the operations, errors and caller duties; the byte layout is in `vault_format.md`.

Sources: `components/19_vault_core/description.md` §2, §3, §5, §6, §7; `components/19_vault_core/tests.md`; `epics/E-29_vault_core.md`; `acceptance_criteria.md` AC-13, AC-14, AC-60, AC-61, AC-62; `restrictions.md` RESTRICT-22, RESTRICT-23, RESTRICT-33.

## Shape

### Operations (Rust API; all pure, no I/O, no network, no logging)

| Operation | Signature (indicative) | Errors (`VaultError`) | Blocking? |
|---|---|---|---|
| `check_passphrase` | `(passphrase) -> Result<(), VaultError>` | `TooShort` (< 12 characters: Unicode scalar values of the prepared passphrase, `vault_format.md`), `TooWeak` (zxcvbn score < 4 on the prepared passphrase) | sync |
| `generate_passphrase` | `(&mut dyn RandomSource) -> Result<String, VaultError>` (6 words, fixed 7,776-word list): the EFF large wordlist, unmodified (Open point 8); words joined by one space; always accepted by `check_passphrase`, because a refused passphrase (a word 5 or more times, about 1.6 * 10^-15) is generated again, at most 4 passphrases in all; each word index takes at most 8 rejected 32-bit values (Lemire rejection) | `Rng` (the source failed, one word took 8 rejected values in a row, or 4 passphrases in a row were refused); never a partial passphrase. A source stuck on one value is not detected in general: six copies of 4,146 of the 7,776 words score 4 and are returned | sync |
| `create_vault` | `(passphrase, name, KdfParams, &mut dyn RandomSource) -> NewVault{header_bytes, recovery_key, vault: UnlockedVault}`; makes the `vault_id` itself; `name` at most 255 UTF-8 bytes, may be empty | `ParamsOutOfBounds{field}`, `TooShort`, `TooWeak`, `Rng`, `TooLarge{limit: 255}` (name), `OutOfMemory` | sync (one Argon2id derivation) |
| `unlock` | `(header_bytes, passphrase, known: Option<&KnownVault>, Platform) -> UnlockedVault` | `HeaderMalformed`, `UnknownVersion`, `ParamsOutOfBounds{field}`, `NotTheKnownVault`, `HeaderRolledBack{seen, pinned}`, `OutOfMemory`, `WrongPassphraseOrTampered`, `KeyCommitmentMismatch`, `HeaderAuthFailed` | sync |
| `unlock_with_recovery` | `(header_bytes, recovery_key text as typed, known: Option<&KnownVault>, Platform) -> UnlockedVault` | the `unlock` family without `OutOfMemory`, plus `RecoveryKeyInvalid` (a typing mistake; the key of another vault is `WrongPassphraseOrTampered`) | sync (no Argon2) |
| `rewrap_header` | `(&UnlockedVault, header_bytes, new_passphrase, KdfParams, known: Option<&KnownVault>, &mut dyn RandomSource) -> RewrappedHeader{header_bytes, known}`; `header_bytes` is the newest header, as the server has it; the result has its generation + 1 | as `create_vault` without the name; `HeaderMalformed`, `UnknownVersion`, `NotTheKnownVault` (another vault, or another header of the same age), `HeaderRolledBack` (older than the open vault or than the record), `KeyCommitmentMismatch`, `HeaderAuthFailed`, `GenerationExhausted` | sync (one Argon2id derivation) |
| `begin_encrypt` | `(&UnlockedVault, &FileId, plaintext_len, max_file_bytes, &mut dyn RandomSource) -> (FileEncryptor, FileEnvelope)`; the chunk size is a constant of the crate (1 MiB), not an argument | `TooLarge{limit}`, `Rng` | sync |
| `FileEncryptor::next_chunk` / `finish` | `(plaintext chunk) -> ciphertext chunk`, the last one included: the encryptor knows the length, so it sets the final flag itself; every chunk but the last holds `chunk_size()` bytes, an empty file is one call with an empty chunk. `finish() -> Result<(), VaultError>`: the whole declared length went through; a revision whose `finish` failed is not committed | `ChunkSize`, `LengthMismatch` | sync |
| `FileEnvelope::from_json` / `to_json` | `(client_meta text as the server returns it) -> FileEnvelope`, and back | `HeaderMalformed`, `UnknownVersion`, `ParamsOutOfBounds{chunk_size}`, `TooLarge{limit}` (more chunks than the 32-bit counter) | sync |
| `begin_decrypt` | `(&UnlockedVault, &FileId, &FileEnvelope) -> FileDecryptor`; the id comes from the encrypted name, never from the envelope | `WrappedKeyRejected` (another file, another vault, altered) | sync |
| `new_recovery_key` | `(&UnlockedVault, header_bytes, passphrase, known: Option<&KnownVault>, &mut dyn RandomSource) -> NewRecoveryKey{header_bytes, recovery_key, known}`; `passphrase` is the present one and must open `header_bytes`; the result has its generation + 1, a new recovery key (text shown once) and the same passphrase | the errors of `rewrap_header`, and `WrongPassphraseOrTampered` for a passphrase that does not open the header | sync (one Argon2id derivation) |
| `FileDecryptor::next_chunk` / `finish` | `(ciphertext chunk) -> plaintext chunk`; every chunk but the last holds `chunk_size()` bytes, tag included; `finish() -> Result<(), VaultError>` | `ChunkAuthFailed{index}` (altered, reordered, foreign, or a wrong final flag), `ChunkSize`, `Truncated`, `TrailingData`; after an error every later call returns the same one | sync |
| `seal_name` | `(&UnlockedVault, name, Option<&FileId>, &mut dyn RandomSource) -> String`: the name of a file with its id, of a folder without; always 1,444 characters, different at every call. The caller first applies the ordinary name rules (`sc_names` `check_name_form`: all but the length), because the server cannot read the name, and warns when the folder already lists it (AC-42) | `TooLarge{limit: 256}` (characters after NFC), `Rng` | sync |
| `open_name` | `(&UnlockedVault, listed name, EntryKind) -> OpenedName{name, file_id: Option<FileId>, server_suffix}`; the kind is the one the listing states; both versions of a name are read | `NameRejected` (altered, another vault, the other kind, or never sealed), `UnknownVersion` | sync |
| `lock` | `(UnlockedVault)` (consumes it); a `FileEncryptor` or `FileDecryptor` still open keeps the key of its one file, so the caller drops those too | none | sync |

### Types

| Type | Shape | Rule |
|---|---|---|
| `KdfParams` | `{m_cost_kib, t_cost, p_cost}` | default 65,536 KiB (64 MiB), t = 3, p = 1; `create_vault` and `rewrap_header` refuse more than 131,072 KiB (128 MiB) on every platform (D48) |
| `Platform` | `Native`, `WebOrMobile` | how much Argon2id memory a header may ask for: 512 MiB or 128 MiB (D48). The caller names it; the WASM and UniFFI adapters always pass `WebOrMobile` |
| `KnownVault` | `{vault_id, generation, seal}`, 56 bytes by `to_bytes` and `from_bytes` (`vault_format.md`, Known vault record) | what a device remembers of a vault (owner decision D53); see the caller duty below |
| `UnlockedVault` | opaque handle carrying `known()` and `name()` | move-only, not `Clone`, no secret and no name in `Debug`, zeroized on `lock` and on drop |
| `NewVault` | `{header_bytes, recovery_key, vault}` | `recovery_key` is the text to show (`vault_format.md`, Recovery key text), wiped on drop, returned once and never kept by the crate. `create_vault` has read it back before it returns |
| `RewrappedHeader` | `{header_bytes, known}` | the client stores `known` once the server has accepted the header, and not before |
| `FileId` | 16 random bytes, opaque | `FileId::new(source)` for a new file, otherwise from `open_name`; none can be taken out of a `FileEnvelope` (D50) |
| `FileEnvelope` | `{header, wrapped_file_key}`, public data; `plaintext_len()`; JSON form for `revisions.client_meta` | layout and JSON form: `vault_format.md` |
| `EntryKind`, `OpenedName` | `File`, `Folder`; `{name, file_id, server_suffix}` | the name is wiped on drop and not in `Debug`; `server_suffix` is what the server added to a conflict copy, unproven text |
| `RandomSource` | trait: fill a caller buffer with random bytes or fail with `Rng` | every key, salt and nonce comes from it; native builds have an OS source; WASM callers pass bytes from `crypto.getRandomValues` |
| `max_file_bytes` | caller-supplied limit | default 104,857,600 bytes (100 MiB) |

`VaultError` (complete set): `TooShort`, `TooWeak`, `Rng`, `ParamsOutOfBounds{field}`, `HeaderMalformed`, `UnknownVersion`, `HeaderAuthFailed`, `WrongPassphraseOrTampered`, `KeyCommitmentMismatch`, `HeaderRolledBack{seen, pinned}`, `RecoveryKeyInvalid`, `TooLarge{limit}`, `ChunkSize`, `LengthMismatch`, `WrappedKeyRejected`, `ChunkAuthFailed{index}`, `Truncated`, `TrailingData`, `NameRejected`, `NotTheKnownVault` (not the header that this device knows), `Closed` (browser and phone exports only: the vault is locked or the file is finished), `GenerationExhausted`, `OutOfMemory` (the Argon2id memory could not be taken). No variant carries a secret, a passphrase or a header field value beyond the named bound field.

### Crate surface (built by E-29/c04, AZ-4007)

What exists in `src/vault-core` before the operations above. The values are stated once, in the rows named in the last column.

| Item | Rust form | Value stated in |
|---|---|---|
| Format version | `constants::FORMAT_VERSION: u8` | `vault_format.md`, row `format_version` |
| Argon2id memory floor and default | `constants::KDF_M_COST_MIN_KIB`, `DEFAULT_KDF_M_COST_KIB: u32` (KiB) | `vault_format.md` row `m_cost`; row `KdfParams` above |
| Argon2id memory caps | `constants::KDF_M_COST_NATIVE_CAP_KIB`, `KDF_M_COST_SHARED_CAP_KIB: u32` (KiB; the second one for WASM, mobile and every creation or rewrap) | `vault_format.md`, row `m_cost` |
| Header length, known vault record, longest name | `constants::HEADER_LEN`, `KNOWN_VAULT_LEN`, `VAULT_NAME_MAX_BYTES: usize` | `vault_format.md`, Vault header |
| Version of a name, longest entry name, length of a sealed one (and of version 1) | `constants::NAME_VERSION: u8`, `ENTRY_NAME_MAX_CHARS`, `SEALED_NAME_LEN`, `SEALED_NAME_V1_LEN: usize` | `vault_format.md`, Encrypted names |
| Argon2id passes and lanes | `constants::KDF_T_COST_MIN`, `KDF_T_COST_MAX`, `KDF_P_COST`, `DEFAULT_KDF_T_COST`, `DEFAULT_KDF_P_COST: u32` | `vault_format.md` rows `t_cost`, `p_cost`; row `KdfParams` above |
| Passphrase minimum | `constants::PASSPHRASE_MIN_CHARS: usize` (characters) | row `check_passphrase` above |
| Passphrase policy (AZ-4008) | `constants::PASSPHRASE_MIN_ZXCVBN_SCORE: u8`; `GENERATED_PASSPHRASE_WORDS`, `PASSPHRASE_WORD_LIST_LEN: usize` | rows `check_passphrase` and `generate_passphrase` above |
| Word list (AZ-4008, D13) | `src/vault-core/data/eff_large_wordlist.txt`, embedded with `include_str!` under `passphrase-policy`; its layout (7,776 lines `<5 dice digits>\t<word>\n`) is checked at compile time and its bytes by a test (108,800 bytes, SHA-256 `addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e`) | `src/vault-core/data/eff_large_wordlist.LICENSE.md` (source, licence, attribution line) |
| Chunk sizes | `constants::CHUNK_SIZE_MIN`, `CHUNK_SIZE_MAX`, `DEFAULT_CHUNK_SIZE: u32` (bytes) | `vault_format.md`, row `file header` |
| Default file limit | `constants::DEFAULT_MAX_FILE_BYTES: u64` (bytes) | row `max_file_bytes` above |
| Randomness | `trait RandomSource { fn fill(&mut self, dest: &mut [u8]) -> Result<(), VaultError>; }`; `OsRandom` (feature `os-rng`, native only) is the only code that reads system randomness | — |
| Bound field | `enum ParamField { MCost, TCost, PCost, ChunkSize }`; `ParamField::name()` gives `m_cost`, `t_cost`, `p_cost`, `chunk_size` | — |
| Error names | `VaultError::name()` gives the variant name the WASM and UniFFI adapters expose; `Display` shows only the named non-secret fields | — |

Features (none on by default): `passphrase-policy` (zxcvbn and the EFF large wordlist; `check_passphrase`, `generate_passphrase`, and `create_vault` and `rewrap_header`, which must not exist without the passphrase rule; a build without it opens vaults and handles files), `os-rng` (`OsRandom`, `getrandom`), `uniffi` (the exports for Kotlin and Swift, `src/phone.rs`; turns on `os-rng` and `passphrase-policy`), `wasm` (the exports for the vault page, `src/web.rs`; turns on `passphrase-policy`), `uniffi-cli` (only the `uniffi-bindgen` binary that generates bindings in CI). The linked core tree (no features) enables no `std` feature; `passphrase-policy` and `uniffi` pull std, and so does `wasm`: the workspace declares `wasm-bindgen` with its default features, which include `std`.

**Licence duty (CC BY 4.0)**: the word list is © Electronic Frontier Foundation under CC BY 4.0. Every app that ships `passphrase-policy` (16 web vault page, 17, 18) shows the attribution line of `src/vault-core/data/eff_large_wordlist.LICENSE.md` on its licences screen. `cargo deny` checks crates only, not this data file.

Build targets are checked by `src/vault-core/ci/vault-core-ci.sh` (legs `native`, `wasm`, `uniffi`, `swift`, `licences`; the `vault-core` job of `.github/workflows/ci.yml`). The Swift leg prints only `NOT-RUN(H-MAC)` without the owner Mac.

### What a device remembers (owner decision D53; duty of every app)

The app keeps `known` per server address and account, never under an id that the server named. It stores it after every successful open, and after a passphrase change once the server accepted the new header; it never replaces a newer record by an older one. It passes the record to the next open and to the next change. After `NotTheKnownVault` or `HeaderRolledBack` nothing opens until the person takes one separate action, "The server was restored from a backup"; the record then gives way when that very header has opened, not before. On the web a hostile server also serves the page, so there the record helps against a mix-up, a changed database or an old backup.

An account can have several vaults (ADR-024), and the app keeps one record for each. The server's id of a vault only says which record to try first. For an offered header the app takes, in this order:

1. the record stored for this server id, when it is of another vault than the header: refused, whatever the server calls it;
2. else the newest record of the account whose first 16 bytes are the header's `vault_id` (bytes 9 to 24). An older header is then refused as rolled back, also under a new server id;
3. else no record: a vault new to this device. It opens without a question, also when the device knows others (owner, 2026-12-22).

After an opening the app keeps one record of the vault, under the server id it was opened by. A new vault never removes the record of another one. The record of the time with one vault per account is found by step 2 and moves to its vault's id at the next open. Limit: a vault that a hostile server made up and offers under a new id is not noticed. Until that next open, the record of the time with one vault does not say which server id it belongs to, so a made-up vault at the old one's id is not noticed either.

A vault that somebody else shares with the person (ADR-021) has a record of its own, kept under the account and that vault's id, so the person's own vaults and a shared one never refuse each other. Only the records of own vaults keep the rules above: for a shared vault the server names the id, so it could make a vault look new to a member; the member's copy is the owner's header, which only the owner writes.

### Exports for the browser and the phones

Both have the same calls, with the names in the style of the language; content passes one chunk per call, never a whole file. Costs are the defaults of `KdfParams`, and the memory cap is always the one of `Platform::WebOrMobile`.

| Export | Result |
|---|---|
| `check_passphrase(passphrase)`, `generate_passphrase()` | nothing; the passphrase |
| `create_vault(passphrase, name)` | `CreatedVault{header_bytes, recovery_key, vault}` |
| `unlock(header_bytes, passphrase, known?)`, `unlock_with_recovery(header_bytes, recovery_key, known?)` | `OpenVault`; `known` is the 56-byte record |
| `new_file_id()` | `FileId`, an opaque object |
| `OpenVault`: `name()`, `known()`, `rewrap_header(header_bytes, new_passphrase, known?)`, `new_recovery_key(header_bytes, passphrase, known?)` | text; the record; `ChangedHeader{header_bytes, known}`; `RenewedRecovery{header_bytes, recovery_key, known}` |
| `OpenVault`: `begin_encrypt(file_id, plaintext_len, max_file_bytes)`, `begin_decrypt(file_id, envelope)` | `FileStream`: `chunk_size()`, `next_chunk(bytes)`, `finish()`, `envelope()` (the text of `vault_envelope` in `client_meta`) |
| `OpenVault`: `seal_file_name(name, file_id)`, `seal_folder_name(name)`, `open_name(listed, kind)` | 1,444 characters; `EntryName{name, file_id?, server_suffix}` |
| `OpenVault`: `lock()` | wipes the vault key and the keys of all files still open; every later call on the vault or on one of its files is `Closed` |

### WASM form (AZ-4013; `wasm-bindgen =0.2.130`, `--target web`)

| Rule | Value |
|---|---|
| Host | a module Web Worker, single-threaded; no threads, no COOP/COEP |
| Randomness | every call that needs random bytes takes a last argument: a `Uint8Array` of `random_len()` bytes, just filled by `crypto.getRandomValues`, never `Math.random`. The array is wiped by the call; one that was used before, or never filled, is `Rng`. The module itself asks JavaScript for no random bytes (checked by `vault-core-ci.sh wasm`) |
| Handles | `CreatedVault`, `OpenVault`, `FileStream`, `FileId` and `EntryName` are JS objects that must be freed; `lock` wipes the keys whether or not they are |
| Sizes | `plaintext_len` and `max_file_bytes` are `BigInt` |
| Errors | an `Error` whose `name` is the `VaultError` name, with its fields (`field`, `seen`, `pinned`, `limit`, `index`) as properties |
| Caller duty | the page terminates the Worker after `lock`, because WASM linear memory cannot be guaranteed wiped (AC-62, NFT-SEC-42) |

### UniFFI form (AZ-4014; UniFFI 0.32.x, the workspace version)

| Rule | Value |
|---|---|
| Library | compiled into the same mobile library as 13 and `mobile_backup` (17 assembles it), only in v1.2 builds |
| Objects | `OpenVault`, `FileStream`, `FileId` are UniFFI objects; the native wrapper owns the handle |
| Calls | blocking, so from a background thread; one vault and its files take turns |
| Errors | `VaultError` as a UniFFI error enum, same names (`VaultException` in Kotlin) |
| Randomness | `OsRandom`, inside the library |
| Wiping | the library wipes its copy of a passphrase. A string or a byte array of Kotlin or Swift is out of its reach |

## Invariants

- Header-supplied KDF parameters, format version, length and generation are checked before any Argon2 work: a rejected header runs 0 derivations, allocates under 8 MiB and returns within 50 ms (AC-61, IT-19-5).
- The same inputs and the same `RandomSource` bytes give byte-identical outputs on native, WASM and UniFFI (IT-19-1).
- Every wrap and content nonce comes from `RandomSource`; a failing source returns `Rng` and emits no bytes (ST-19-4).
- A fresh file key per `begin_encrypt` call (per revision); the key-wrap AAD binds `vault_id`, `file_id` and the format version, not the parent folder, so a move inside one vault needs no re-wrap (AC-60 as reworded at Step 5).
- `FileDecryptor::finish` never returns Ok for an altered, truncated, reordered or extended stream (AC-13).
- `unlock` and `unlock_with_recovery` with `known = Some(k)` open the header of `k` or a newer one of the same vault, nothing else, and refuse the rest before any key derivation; `None` accepts any (stated limit).
- Commitment, tag and checksum comparisons are constant-time.
- No secret appears in `Debug`, `Display`, panics, logs or error values (ST-19-1).
- Nothing in this crate is linked into v1.0 or v1.1 release builds (ADR-016, FT-P-73).

## Non-Goals

- Not covered: the byte layout (`vault_format.md`); storage of the header (E-30, `contracts/20_vault_service/vault_http_api.md`); the vault page UI, unlock attempt limits and product text placement (E-26/n01).
- Not covered: share links for vault files (not in v1.2).

## Versioning Rules

- **Breaking**: an operation, type or `VaultError` variant removed or renamed, a signature changed, any output change for the same inputs (that is a format change: `vault_format.md` bumps `format_version`).
- **Non-breaking**: a new operation, a new optional parameter with the old default.
- While `Status` is draft (no vault client uses it yet), a signature may still change; the version says so.

## Test Cases

| Case | Input | Expected | Notes |
|---|---|---|---|
| vectors | `vectors/vault-v1.json` with its deterministic `RandomSource` | byte-identical on native, WASM, Kotlin (Swift at the release gate) | IT-19-1 |
| bounds-before-kdf | header with `t = u32::MAX`; `m` above the cap | `ParamsOutOfBounds{field}`, 0 derivations, < 50 ms | IT-19-5, NFT-SEC-41 |
| round-trip | sizes 0, 1, chunk - 1, chunk, chunk + 1, 2, 16, 16 chunks + 1 at 64 KiB and 4 MiB | equal BLAKE3 after decrypt | IT-19-2, FT-P-46 |
| tamper | flip, swap, drop, duplicate, append, final-flag cases | `ChunkAuthFailed{index}`, `Truncated` or `TrailingData`; never Ok | IT-19-3, FT-N-13 |
| swaps | 1,000 seeded swaps across files and vaults | 1,000 rejected; same-vault move opens | IT-19-11, FT-N-15 |
| known vault | the header of another vault with the same passphrase; a second header of the same generation | `NotTheKnownVault`, 0 derivations | D53 |
| rollback | header generation 1, known generation 2 | `HeaderRolledBack{seen: 1, pinned: 2}` | IT-19-8 |
| passphrase | 11 characters; score 3; score 4; generated | `TooShort`; `TooWeak`; Ok; Ok | IT-19-9, FT-N-37 |
| size-limit | 100 MiB + 1 with the default limit | `TooLarge{limit: 104857600}` | IT-19-12, FT-N-14 |

## Open points

1. Decided 2026-12-15 (AZ-4010): `GenerationExhausted`.
2. Decided 2026-12-15 (owner decision D51): `vault_format.md`, Recovery key text.
3. Decided 2026-12-15 (owner decision D52): `vault_format.md`, Prepared passphrase.
4. Decided 2026-12-15 (D49, D50): the chunk size is only in the file header; new files use 1 MiB, a constant of the crate, and the crate's tests write files with the smallest and the largest size.
5. Decided 2026-12-16 (AZ-4014): the phone library reads the system's random source itself (`OsRandom`), so no key is made of bytes that passed through the app.
6. Decided 2026-12-15 (owner decision D48, AZ-4005): WASM and mobile open headers up to 128 MiB, native up to 512 MiB; creation and rewrap at most 128 MiB everywhere. Each adapter passes its own cap to the one validator: the cap cannot follow from the operating system or from the `uniffi` feature, because CI runs the UniFFI build on a desktop JVM and the native tests with that feature on.
7. If zxcvbn plus the word list is too large for WASM, the web page uses `zxcvbn-ts` and only the length rule lives here (19 risk 5); the passphrase rule would then exist twice. Measured (AZ-4008, 19 §5): zxcvbn adds about 840 KB gzip to the WASM module and `zxcvbn-ts` is about 880 KB, so the fallback saves nothing; the web page uses `check_passphrase` from this crate. `generate_passphrase` (the EFF list and its line-offset table) adds 142,507 bytes raw / 62,056 gzip: 2,473,157 / 909,676 with both operations (19 §5, 2026-11-29).
8. Decided (owner decision D13, 2026-11-29): the 7,776-word list of `generate_passphrase` is the EFF large wordlist, committed unmodified (row Word list above), one space between words, a refused draw drawn again. Its licence is CC BY 4.0 with the attribution duty above; the licence wording of the 2016 file and CC BY 4.0's clause against technological measures in an App Store build go to the legal review of ADR-011.
9. zxcvbn reads the clock: the current year for date and year patterns, and a timer. A passphrase containing a recent year can change verdict at a year boundary, and the WASM module with `passphrase-policy` imports `Date` and `performance` from JavaScript.
10. Zeroization limits of the strength check: zxcvbn 3.1.1 copies the passphrase (its first 100 characters, a lower-case copy, and the matched substrings in `Entropy.sequence`) into heap allocations that it frees without zeroizing (`check_passphrase` cannot wipe them; zxcvbn is not patched). Callers that need the passphrase wiped cannot rely on this crate for that step; on WASM no wipe is guaranteed anyway and the page terminates the Worker (AC-62). `generate_passphrase` runs the same check on each passphrase it draws, so the same copies exist for generated passphrases; its own buffers (word indexes, refused passphrases) are zeroized, and the returned `String` is the caller's to wipe; whether it returns `Zeroizing<String>` instead is decided with the exports (E-29/c10), when its first caller exists.
11. Closed 2026-12-15 (AZ-4012): `chacha20` 0.10.2 does not wipe the subkey it derives from the key and the first 16 nonce bytes, and every moved value leaves a copy on the stack. Each operation that handles a key therefore overwrites the stack it used (64 KiB) before it returns. `tests/wiping.rs` searches the whole memory of the process after every operation, for this subkey too.

## Change Log

| Version | Date | Change | Author |
|---|---|---|---|
| 1.0.0 | 2026-11-04 | Initial contract | decompose Step 2 (B13) |
| 1.1.0 | 2026-11-28 | Crate surface of the skeleton recorded (constant names, `RandomSource` signature, `ParamField`, features, CI legs); no operation, error or value changed | AZ-4007 (batch 142) |
| 1.2.0 | 2026-11-28 | `check_passphrase` built (feature `passphrase-policy`); passphrase-policy constants added to the crate surface; WASM size measured (Open point 7); Open points 8 (word list not named), 9 (zxcvbn reads the clock) and 10 (zeroization limits of the strength check) added; "characters" defined as Unicode scalar values; no operation, error or value changed | AZ-4008 (batch 143) |
| 1.3.0 | 2026-11-29 | `generate_passphrase` built: the EFF large wordlist, unmodified (owner decision D13; row Word list, licence duty), one space between words, a refused passphrase generated again (at most 4, then `Rng`); Open point 8 decided; Open points 7 (size with the list) and 10 (generated passphrases) updated; no operation, error or value changed | AZ-4008 (batch 145) |
| 1.4.0 | 2026-12-15 | Argon2 memory caps decided (owner decision D48): 128 MiB for WASM, mobile and every creation or rewrap; native opens up to 512 MiB; Open point 6 closed. No operation or error changed | AZ-4005 |
| 2.0.0 | 2026-12-15 | `create_vault`, `unlock`, `unlock_with_recovery` and `rewrap_header` built: the crate makes `vault_id` and takes the vault's name; `Platform` names the memory cap; a rewrap takes the current header, the costs and the pin and returns the new generation; new errors `GenerationExhausted` and `OutOfMemory`; `passphrase-policy` also gates creation and rewrap; Open points 1 to 4 decided (D49 to D52) | AZ-4009, AZ-4010 |
| 3.0.0 | 2026-12-15 | File encryption built: `begin_encrypt` takes the size limit, `FileId` is a type of its own, the last chunk comes from `next_chunk` and `finish` only confirms; `FileEnvelope::from_json` carries the checks of the envelope; error `Reordered` removed, because a reordered chunk looks like an altered one; Open point 11 added | AZ-4011 |
| 3.1.0 | 2026-12-15 | `lock` built. No key is left in memory after an operation but the one copy an open vault, encryptor or decryptor holds; an open encryptor or decryptor outlives `lock` with the key of its one file; Open point 11 closed | AZ-4012 |
| 3.2.0 | 2026-12-16 | `seal_name` and `open_name` built (owner decision D54), with the types `EntryKind` and `OpenedName` and the error `NameRejected` | AZ-4659 |
| 4.0.0 | 2026-12-16 | `KnownVault` replaces the bare counter in `unlock`, `unlock_with_recovery`, `rewrap_header` and `RewrappedHeader`, with the error `NotTheKnownVault` (owner decision D53); the exports for the browser and the phones built, with the error `Closed`; `uniffi` and `wasm` turn on the features they need; Open point 5 decided | AZ-4013, AZ-4014 |
| 4.1.0 | 2026-12-19 | `new_recovery_key` and its browser export: a new recovery key for an open vault, checked by the present passphrase; no existing operation changed | AZ-4706 |
| 4.2.0 | 2026-12-19 | What a device remembers: a vault shared with the person has its own record, by vault id (ADR-021); no operation changed | AZ-4713 |
| 4.3.0 | 2026-12-22 | What a device remembers: a record for each of the account's vaults and which one is tried (ADR-024); no operation changed. The phone app follows with its own list of vaults | AZ-4754 |
| 5.0.0 | 2026-12-23 | `seal_name` writes names of version 2: 1,444 characters, up to 256 characters of name (owner decision D73); `ENTRY_NAME_MAX_BYTES` became `ENTRY_NAME_MAX_CHARS`; `open_name` reads both versions | AZ-4779 |
