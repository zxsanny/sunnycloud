# Spike record AZ-4006: file-envelope size and JSON form vs the `revisions.client_meta` CHECK bound [v1.2]

**Ticket**: AZ-4006 (E-29/c03), component 19_vault_core
**Run**: 2026-11-28, batch 142
**Host**: developer workstation; PostgreSQL 18.6 (the dev database of `scripts/ci/README.md`, 127.0.0.1:57432), read-only `SELECT`s on literals and on `pg_constraint`

## Result in short

The vault file envelope is 104 bytes. Decided 2026-11-29 (owner decision D9): the single string `vault_envelope` (see Outcome below). The two candidate forms were: the object `vault` with two fields, 179 bytes as sent and 183 as stored, and one string `vault_envelope`, 160 sent and 161 stored (what PostgreSQL measures). The bound already in the schema is 4,096 bytes, so either fits more than 20 times over; the largest camera-backup value known today is 86 bytes stored (188 with an assumed link and time key). No migration and no E-13 task is needed. The form, the key rule and the bound wait for the owner (D9); `file_id`, which may add 16 bytes, is open point 8 of `vault_format.md`. Nothing here is frozen.

## Inputs

| Fact | Evidence |
|---|---|
| The CHECK bound: `octet_length(client_meta::text) <= 4096` on `client_meta jsonb` | `src/migrations/20261106130000_create_tree_tables.up.sql:49`, `:59`; the only migration that touches `client_meta`. The migrated test database `sc_testdb_t_1795859446_…` reports `CHECK ((octet_length((client_meta)::text) <= 4096))` |
| The data model names a CHECK but no number | `_docs/02_document/data_model.md:213` |
| The CHECK is enforced (a commit over the bound is refused with `CHECK_VIOLATION`) | `src/components/02_tree/tests/tree/constraints.rs:317` |
| Envelope parts: file header (`format_version`, `chunk_size`, `plaintext_len`, 19-byte nonce prefix) and wrapped file key (24 + 32 + 16 bytes) | `_docs/02_document/contracts/19_vault_core/vault_format.md:43-44` |
| Widths of `chunk_size` and `plaintext_len` are not stated; taken from the crate's types: `u32` and `u64`; `format_version` is 1 byte (`u8`) | `src/vault-core/src/constants.rs:5`, `:24-25`, `:28` |
| Camera-backup keys written today: `device` (UUID text), `asset_id` (`i64` as text) | `src/mobile_backup/src/backup/pipeline.rs:268-270` |
| A "link to the original" is promised in `client_meta`, but no key name exists in code or docs (`linked_from` is a checkpoint column) | `_docs/02_document/components/17_android_app/description.md:91`; `_docs/02_document/epics/E-27_android_app.md:99`, `:145` |
| A client may send the file time inside `client_meta` (no key name) | `_docs/02_document/contracts/11_http_api/api_v1_surface.md:288` |
| The server reads only `device` (index and reinstall rebuild) | `src/migrations/20261106130000_create_tree_tables.up.sql:63`; `src/components/02_tree/src/revision_repo.rs:39-43` |
| The server returns `client_meta::text`, the jsonb text form, not the bytes the client sent | `src/components/02_tree/src/reader_repo.rs:40`; `src/components/02_tree/src/revision_repo.rs:22`, `:33` |
| Camera backup into a vault is refused, so one revision never carries both kinds of keys | `_docs/02_document/components/19_vault_core/description.md:15` |

## How it was computed

The envelope types do not exist in code yet (`vault-core` holds only the skeleton of AZ-4007; the envelope is E-29/c08), so the length comes from the documented widths above. A scratch script built 1,000 envelopes from random bytes in each JSON form, checked that each one parses back to the same value, and recorded the compact length (what a client sends). PostgreSQL 18.6 then measured each form with the CHECK's own expression, `octet_length(j::jsonb::text)`. Its jsonb text output adds a space after every `:` and `,` and orders keys by length, then by bytes. The script's model of that output gave the same numbers as the server for every row below. The script stays in the session scratchpad and is not part of the repository.

Binary envelope: file header 1 + 4 + 8 + 19 = 32 bytes; wrapped file key 24 + 32 + 16 = 72 bytes; together 104 bytes. Every byte is fixed-width, so every JSON form below has one length for all envelopes (1,000 of 1,000 the same).

| Form | Example shape | Sent (compact) | Stored (jsonb text, what the CHECK measures) |
|---|---|---|---|
| A: one value, base64url without padding | `{"vault":"<139 chars>"}` | 151 B | 152 B |
| B (D9 option A): two parts, base64url without padding | `{"vault":{"header":"<43 chars>","wrapped_key":"<96 chars>"}}` | 179 B | 183 B |
| D (D9 option B, second opinion): one string, header and wrapped key concatenated, base64url without padding | `{"vault_envelope":"<139 chars>"}` | 160 B | 161 B |
| B': two parts, hex | `{"vault":{"header":"<64 chars>","wrapped_key":"<144 chars>"}}` | 248 B | 252 B |
| Camera backup today | `{"device":"<uuid>","asset_id":"-9223372036854775808"}` | 83 B | 86 B |
| Camera backup with a link and a time key (assumed names `linked_from`, `client_mtime`) | as above plus a UUID and an RFC 3339 time with microseconds | 181 B | 188 B |

If the freeze (E-29/c01) picks other widths for `chunk_size` or `plaintext_len`, each 4 bytes of binary change form B by 5 or 6 characters. The result stays far below the bound.

## Bound (AC-2)

The bound must be at least the largest of these values plus a stated margin. The largest stored value is 188 B, so the existing 4,096 B leaves a margin of 3,908 B, more than 20 times the largest value. A vault revision that also carried a time key (about +45 B) would still be under 250 B. **The bound fits as written; it needs no change, no migration and no E-13 task. Owner confirmation pending.**

## Field names and the key rule (AC-3)

Candidate rules, one per D9 option, to be written next to the bound in `data_model.md` once D9 is answered. For D9 option A (the first draft's):

> `client_meta` is a JSON object. A vault revision carries exactly one top-level key, `vault`, whose value is the envelope object of `vault_format.md`. No other writer uses the key `vault`, and a vault revision carries no camera-backup key (`device`, `asset_id`, the link to the original). The CHECK bound (4,096 bytes of the stored jsonb text) holds the largest camera-backup value and the vault envelope (183 bytes) with a wide margin.

For D9 option B (the second opinion's): a vault revision carries only `vault_envelope`, and every key starting `vault_` is reserved for the vault.

No vault name equals a camera-backup key: the vault names are `vault`, `header` and `wrapped_key`, and the camera keys are `device`, `asset_id` and the unnamed link. The nested `header` and `wrapped_key` sit inside `vault`, so they cannot meet a top-level key. A vault revision has no `device` key, so `revisions_client_device_idx` and the device listing of the reinstall rebuild never return it.

## Findings for the format and its tests

1. The CHECK measures the jsonb text form, not the client's bytes (183 B vs 179 B for form B). The length that matters for the bound is the stored one.
2. JSON text does not come back byte-equal through the server. PostgreSQL normalises the spacing and the key order, and the server returns that text. IT-19-7 and the `envelope-json` case of `vault_format.md` can hold only as "parse the JSON and get the same envelope bytes, and the length stays constant". Comparing the JSON text with the text sent would fail. `vault_format.md` now says so in the JSON-form row; the test case row is unchanged.
3. The link-to-original key of camera backup has no name anywhere (17, E-27). Under the rule above any name except `vault` is safe; the name itself is the owner of 17's to choose.

## D1: JSON form of the envelope (owner decision D9; settled with the format freeze)

**Question.** Which JSON shape and encoding goes into `client_meta`? The bound does not decide it: every option fits.

| Option | Stored length | Cost | Undo |
|---|---|---|---|
| A: one base64url value of the 104 bytes under `vault` | 152 B | the smallest, but the contract describes an object carrying both parts (`vault_format.md:45`) and the API type has two fields (`FileEnvelope{header, wrapped_file_key}`, `vault_core_api.md`), so it would need a wording change | change the encoder before the freeze |
| **B: object `vault` with `header` and `wrapped_key`, base64url without padding (RFC 4648 §5)** | 183 B | maps one to one onto the two parts and the API type; base64url needs no JSON escaping and is the JOSE convention | as A |
| B': as B, hex | 252 B | 38% longer and nothing gained | as A |
| C: one JSON member per header field (numbers for `chunk_size`, `plaintext_len`) | varies | breaks the "constant length" invariant (`vault_format.md:45`): numbers vary in digits | — |

**First draft recommendation**: form B of this table, because it maps one to one onto the contract's two parts and the API type. After the second opinion below the session recommends its single-string form instead (D9 option B; this table's form B is D9 option A). Nothing is binding until the owner answers D9 and E-29/c01 freezes the format.

## Second opinion on D1 (independent agent, 2026-11-28)

Run per `autodev/protocols/design-decisions.md` with the committed contracts only (not this record). **Result: differs.**

- Same: the 4,096-byte bound fits with no migration (161 B stored for its form; margins about 3,900 B); the length must be constant, so header fields as JSON numbers (form C) are out; base64url without padding (the workspace already uses `URL_SAFE_NO_PAD`: `src/components/06_sharing/src/grant.rs:8`, `src/components/01_identity/src/provider/apple_secret.rs:6`; `base64` is pinned `alloc`-only at `src/Cargo.toml:83`); a vault revision never carries `device`, which the server filters on (`src/components/02_tree/src/revision_repo.rs:43`).
- Different: one string value `{"vault_envelope":"<base64url of header || wrapped key>"}` (160 B sent, 161 B stored) and every key starting `vault_` reserved for 19, instead of the object `vault` with two fields. Reason given: the value is always used whole, one decode and one length check, and the split point between header and wrapped key (which can move with `format_version`) stays inside the versioned bytes instead of in the JSON contract.
- New finding: `file_id` is bound by both AADs (`vault_format.md:44`, `:52`) but defined nowhere. A server node id does not exist before the first commit and changes for a server-made conflict copy; a client-chosen id must be stored with the revision, most likely inside the envelope bytes (+16 B: 182 B stored in the single-string form, 204 B in form B). Recorded as open point 8 of `vault_format.md`; it changes the constant of AC-1 and is frozen with the format (E-29/c01).
- Further risks it names, for the envelope task (E-29/c08) and the vault page: a client that commits a vault revision without the envelope makes it unreadable for good (vault-core should return the finished `client_meta` value from `begin_encrypt`); the plaintext-key dump check of 20 (`components/20_vault_service/tests.md:71`) scans raw bytes and would miss a key leaked in base64url or hex.

The decision went to the owner as D9 (`_docs/OPERATOR_TODO.md`).

**Outcome (2026-11-29)**: the owner chose the single string: `{"vault_envelope":"<base64url of header || wrapped key>"}`, every key starting `vault_` reserved for 19, the 4,096-byte bound unchanged. Written into `vault_format.md` (JSON-form row, open point 4, version 1.2.0) and next to the bound in `data_model.md` (`revisions.client_meta`). The constant length (161 bytes stored today, 182 with a 16-byte `file_id`) is final when E-29/c01 freezes the widths and point 8. Carried to the envelope task (E-29/c08): vault-core should return the finished `client_meta` value, so no client can commit a vault revision without its envelope; the plaintext-key dump check of 20 should also look for base64url.

## Results

| AC | Status | Evidence |
|---|---|---|
| AC-1 Length and form recorded | PASS (owner-approved form, D9 2026-11-29): `vault_format.md` names the field `vault_envelope`, base64url without padding, 160 B sent and 161 B stored; the widths of `chunk_size` and `plaintext_len` and point 8 (`file_id`, +21 B stored) are frozen with E-29/c01 | this record; `vault_format.md` JSON-form row and open point 4 |
| AC-2 Bound agreed | PASS: the bound stays 4,096 B (≥ 188 B + margin 3,908 B), recorded as a number in `data_model.md`; no E-13 change and no migration; the owner answered D9 with the bound unchanged | `20261106130000_create_tree_tables.up.sql:59`; PostgreSQL measurement above |
| AC-3 Keys do not collide | PASS: `vault_envelope` and the reserved `vault_` prefix meet no camera-backup key (`device`, `asset_id`); the rule is written next to the bound in `data_model.md` | `pipeline.rs:268-270`; rule text above |
| IT-19-7 spec gap | Resolved 2026-11-29 (`_docs/02_document/tests/spec-gaps.md:97`) | — |
