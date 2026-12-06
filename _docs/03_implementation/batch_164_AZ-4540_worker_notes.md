# Batch 164, AZ-4540 worker notes (key delivery and the rotation gate)

Component 21 (`sunnycloud-data-server`) was an empty crate; this task adds key delivery on the main server, the rotation gate and its start check, and the data server's bundle receiver. Paths are relative to `src/components/21_data_server/` unless given in full.

## Blocker for the parent

`python3 scripts/ci/layering.py src` FAILS on the workspace rule: `sqlx` and `sc_db` are banned for crates not on `SQLX_USERS` / `SC_DB_USERS`, and 21 needs both (the spec puts its `data_servers` statements in 21). `scripts/ci/layering.py` is outside my file list. Fix: add `"sunnycloud-data-server"` to both lists (`scripts/ci/layering.py` lines 44-46 and 49-53). Checked with a patched copy in the scratchpad: all 19 rules hold then.

## What was built, per AC

| AC | Built | Where |
|---|---|---|
| AC-1 | `MainKeyDelivery::sealed_bundle`: one-statement version raise + public key read (system scope), then `seal_ring`, `ReplicationAccess::create`, outer HPKE seal bound to id and version | `src/delivery/mod.rs:56`, `src/delivery/key_repo.rs:12,35`, `src/bundle/mod.rs:59`, `src/bundle/suite.rs:29` |
| AC-1 | Bundle plaintext format and its strict decoder | `src/bundle/mod.rs` (encode, `decode` at :116) |
| AC-2 | `KeyBundleReceiver::receive`: older version refused, open with own secret, id and clear version, `install_sealed_ring` (anchor), state folder written version last; refusals are `BundleRejected` | `src/receiver/mod.rs:54`, `src/receiver/state.rs:26,39` |
| AC-2 | `AlarmCode::KeyBundleRejected` | `src/contracts/src/data_server/server_role.rs:20-22` |
| AC-3 | `gate`, `override_gate` (07's admin rule, audited in the same transaction), `confirm` | `src/delivery/mod.rs:89,120,132,170`, `src/delivery/key_repo.rs:16-33,51-110` |
| AC-3 | Start check `check_current_key` naming missing servers and `OVERRIDE_COMMAND` | `src/start_check.rs:12,53` |
| AC-4 | With no data server `gate` returns no missing server, nothing written | covered by the gate query; test below |

Coordinator points (batch 164 review): (1) the outer seal is one private module, `src/bundle/suite.rs`, the only `hpke` user in 21, interface `seal(plaintext, recipient, id, version)` / `open(sealed, secret, id, version) -> plaintext`; 21 has no normal dependency on `sunnycloud-blobstore` (dev-dependency only). (2) The replication password is made in one call, `src/delivery/mod.rs:71-77`. (3) `KeyRefresh::key_ids` are what `install_sealed_ring` returned (held in the key folder, loaded at the next start); "confirm only loaded ids" may follow.

## Tests

Real PostgreSQL 18 through `sc_testdb`, real 04 `MasterKeyring`s on temporary volumes (main: configured key files; data server: `with_key_folder`), real X-Wing key pairs (`generate_recipient_key_pair`), a `ReplicationAccess` double. Rows come from a factory inserting as the schema owner (`tests/key_delivery/support.rs`).

| AC | Test | Outcome |
|---|---|---|
| AC-1 | `seal::a_bundle_opens_only_with_its_own_key_pair_id_and_version` | wrong key pair, wrong id, changed clear version: `BundleRejected`, nothing written; right ones open, ids [1, 2] |
| AC-1 | `seal::the_bundle_carries_ring_current_id_key_check_and_a_fresh_password` | versions 1, 2; key files, `current` = 2, `.keycheck`, password of the 2nd seal, modes 0700/0600; no key or password bytes in sealed bytes |
| AC-1 | `seal::unknown_waiting_and_revoked_servers_get_no_bundle` | `NotFound`, no version raised |
| AC-3 | `seal::confirm_records_held_ids_and_refuses_a_version_never_sealed` | newer version and revoked: `NotFound`, row unchanged; then ids [1, 2] and last contact stored |
| - | `seal::debug_of_a_bundle_and_of_the_errors_shows_no_secret` | placeholders only |
| AC-2 | `receive::an_older_version_is_rejected_and_changes_nothing` | `BundleRejected`, files identical |
| AC-2 | `receive::a_ring_the_key_check_does_not_anchor_is_rejected_and_changes_nothing` | other key 1 from a second main: `BundleRejected`, files identical |
| AC-2 | `receive::damaged_bytes_are_rejected_and_change_nothing` | suite id, encapsulated key, ciphertext, tag, truncated, empty: `BundleRejected`, files identical |
| AC-4 | `gate::with_no_data_server_the_gate_passes_and_nothing_changes` | passes; no row in `data_servers`, overrides, `audit_log` |
| AC-3 | `gate::only_a_confirmed_enrolled_server_lacking_the_key_holds_the_gate` | of confirmed-lacking, confirmed-holding, never-confirmed, revoked, waiting: only the first is missing; start check refuses naming it |
| AC-3 | `gate::a_non_admin_cannot_override_and_nothing_changes` | user session, admin device: `Forbidden`, no override, no audit row |
| AC-3 | `gate::the_admin_override_lets_the_key_pass_is_audited_and_repeatable` | passes after override, per key id, 1 override row (the admin's), 2 audit rows |
| - | `key_delivery_logs::seal_install_refusal_and_override_log_no_secret` | log lines present, no key, password or sealed bytes |
| unit | `bundle::tests::*` (format round trip, trailing/short refused; `Debug`), `delivery::tests::only_an_admin_session_or_the_operator_may_override`, `start_check::tests::the_check_names_every_missing_server_and_the_override_command` | pass |

## Commands (from `src/` unless noted)

- `cargo clippy --locked --workspace --all-targets -- -D warnings`: exit 0
- `cargo test --locked -p sunnycloud-data-server --no-fail-fast`: 4 unit + 12 + 1 passed
- `cargo test --locked -p contracts`: passed
- repo root `scripts/ci/check-db-gates.sh`: 5 of 5 passed; `check-no-sql-now.sh`, `check-audit-sql.sh`: OK
- repo root `python3 scripts/ci/layering.py src`: FAILED (see Blocker); with the two names added (scratchpad copy): 19 rules hold
- repo root `scripts/ci/check-licence.sh`: OK. `Cargo.lock` gained only 21's dependency edges (no new package), so `audit.sh` was not run.
- `rustfmt --edition 2024` on the changed Rust files only.

## Choices

| Choice | Clear / unclear |
|---|---|
| Non-admin = 07's `authorize` rule (session principal with `Role::Admin`, or `Operator`) | clear (follows `07_admin/src/actor.rs`) |
| Receiver accepts an equal version, refuses only a lower one | clear (spec: "lower than the one it holds") |
| `gate` key id 0 or less is `NotFound`; positive ids always answered | unclear (the main server cannot know unknown positive ids without its keyring) |
| `HistoryCapNotSet` from `ReplicationAccess::create` becomes `Unexpected` | unclear (`KeyDeliveryError` has no fitting variant) |
| Fingerprint carried as opaque bytes (`Option<Vec<u8>>`), file `db_cert_fingerprint` removed when a bundle has none | unclear (AZ-4518 decides its form) |
| Takeover secrets format (u8 name length, u16 value length), parsed but not stored | unclear (takeover tasks fill it) |
| Override command text `sunnycloud admin key-gate-override --key-id <id>` | unclear (AZ-4521 adds the command; one constant to change) |
| Every override call writes an audit row; the first override row (and its `overridden_by`) is kept | clear (spec: audited, repeatable) |
| `confirm` overwrites the stored ids with the ones given (no union); an older version is accepted | unclear (ids only grow on a data server, so a late older confirm could briefly under-report) |
| Row `bundle_version` = last sealed version, while `DataServerView::bundle_version` says "last confirmed" | unclear (one column; AZ-4511's list should say "last sealed" or a column be added) |
| Log lines carry no data server id (no such field in the `sc_observability` schema assumed); errors carry it in the fault | clear |

## Files

Changed: `src/components/21_data_server/Cargo.toml`, `src/components/21_data_server/src/lib.rs`, `src/contracts/src/data_server/server_role.rs`, `src/Cargo.lock`, `scripts/ci/run-system-allowlist.txt`, `_docs/02_document/contracts/21_data_server/ports.md`, `_docs/02_document/components/21_data_server/description.md`, `_docs/02_tasks/todo/AZ-4540_key_delivery_and_rotation_gate.md`.
New: `src/components/21_data_server/src/{fault.rs,start_check.rs}`, `src/bundle/{mod.rs,suite.rs}`, `src/delivery/{mod.rs,key_repo.rs}`, `src/receiver/{mod.rs,state.rs}`, `tests/key_delivery/{main.rs,support.rs,seal.rs,receive.rs,gate.rs}`, `tests/key_delivery_logs/main.rs`, this file.

## Rework for D19-D21

The owner's decisions D19 ("One seal in 04"), D20 ("Reload in place") and D21 ("Apply on confirm") replaced parts of the build above. Paths relative to `src/components/21_data_server/`.

### What changed

| Decision | Change | Where |
|---|---|---|
| D19 | `src/bundle/{mod.rs,suite.rs}` deleted, `hpke` dropped from `Cargo.toml`. 21's bytes (`SCKB`, format 1, password, fingerprint, takeover secrets; trailing bytes refuse) are now the `extra` of 04's `seal_ring(recipient, SealContext { id, version }, extra)`; the bundle is 04's `SealedRing`. The receiver calls `install_sealed_ring(sealed, secret, SealContext { own id, clear version })` and parses the extra bytes before writing its state | `src/extra.rs`, `src/delivery/mod.rs` (`sealed_bundle`), `src/receiver/mod.rs` (`receive`) |
| D20 | The ids returned and confirmed are `InstalledRing.keyring.key_ids` (loaded by the running ring) | `src/receiver/mod.rs` |
| D21 | `sealed_bundle` no longer calls `ReplicationAccess::create`; after the version raise it makes a 64-hex-character password, its SCRAM-SHA-256 verifier (Rust, PBKDF2 one block over `hmac`/`sha2`), stores the verifier as pending (one statement), then seals. `confirm` returns `Confirmed`: read the row, `set_verifier` outside any transaction for the pending version, then one statement records ids, `confirmed_bundle_version`, contact, `live_password_version` and clears the pending verifier if still that version's | `src/scram.rs`, `src/delivery/{mod.rs,key_repo.rs}` |
| D21 | Receiver keeps the password as `replication_password.pending` + `pending_version`; `confirmed(version, Confirmed) -> bool` promotes it only on `password_live` for that version; `pending_version()` reports a waiting one after a restart. `receive` now returns `ReceivedBundle { version, key_ids }` | `src/receiver/{mod.rs,state.rs}` |

New statements in `src/delivery/key_repo.rs`, all in system scope through `run_system` (file already in `scripts/ci/run-system-allowlist.txt`, no change there): `STAGE_PASSWORD`, `CONFIRM_READ`, and `CONFIRM` rewritten. No dynamic SQL.

`DataServerView::bundle_version` should read `confirmed_bundle_version`: 21 builds no views yet (`list` is AZ-4511), so this is for AZ-4511.

### Tests (rework)

| AC | Test | Outcome |
|---|---|---|
| unit | `scram::tests::the_verifier_matches_a_known_vector` | `pencil` with salt `W22ZaJ0SNY7soEsUEjb6gQ==` gives the PostgreSQL/Python verifier |
| unit | `scram::tests::passwords_and_salts_are_fresh_and_the_password_is_ascii_hex`, `extra::tests::*` (round trip, trailing/short, other magic/format/flag, `Debug`) | pass |
| AC-1 | `seal::the_bundle_carries_ring_current_id_key_check_and_a_fresh_password` | now also: passwords differ per seal, pending verifier on the row is made from the bundle's password (salt recomputed), no `set_verifier` at seal, pending files 0600, nothing live yet |
| AC-1 | `seal::unknown_waiting_and_revoked_servers_get_no_bundle` | also no pending verifier stored |
| AC-2 | `receive::malformed_extra_bytes_are_rejected_and_the_state_does_not_change` | empty, magic only, junk, trailing byte: `BundleRejected`, files unchanged |
| AC-5 | `confirm::only_the_pending_version_applies_its_verifier_and_only_once` | seal 1, 2; confirm 1: not live, nothing applied; confirm 2: live, the verifier of bundle 2's password applied once, pending cleared, live 2; confirm 2 again: live, nothing applied; confirm 1 again: not live |
| AC-5 | `confirm::a_revoked_server_confirmation_is_not_found_and_applies_nothing`, `confirm::an_absent_login_is_unexpected_and_nothing_becomes_live` | as named |
| AC-5 | `confirm::confirm_records_loaded_ids_and_refuses_a_version_never_sealed` | moved from `seal.rs`; also version 0 refused, answer `live` |
| AC-5 | `receiver_password::the_pending_password_becomes_live_only_on_live`, `…::a_not_live_answer_keeps_the_live_password_and_the_pending_one`, `…::a_pending_password_left_by_an_earlier_run_is_reported_and_confirmed_again` | as named |
| AC-6 | `receiver_password::installed_keys_are_usable_at_once_and_confirmed_as_loaded` | the same `MasterKeyring` that installed bundle 2 unwraps a data key wrapped under new key 3 at once (refused before); confirmed ids [1, 2, 3] |

The `ReplicationAccess` double (`tests/key_delivery/support.rs`, `RecordingReplication`) records `set_verifier` calls and panics on `create`/`remove`.

### Commands (rework)

- `cargo build -p sunnycloud-data-server` (the one call without `--locked`): `Cargo.lock` gains only 21's edges (base64, getrandom, hmac, sha2; no `hpke`); no new package.
- `cargo clippy --locked -p sunnycloud-data-server --all-targets -- -D warnings`: exit 0.
- `cargo test --locked -p sunnycloud-data-server --no-fail-fast`: 7 unit + 20 + 1 passed.
- `python3 scripts/ci/layering.py src`: 19 rules hold. `scripts/ci/check-db-gates.sh`: 5 of 5.

### Choices (rework)

| Choice | Clear / unclear |
|---|---|
| Staging statement refuses when a newer version is already pending or live; no match is `NotFound` (revoked meanwhile, or overtaken by a concurrent seal) | unclear (overtaken is not really "not found"; the caller fetches again) |
| Password stored as pending before `seal_ring` (spec order); a failed seal leaves a pending verifier no data server holds, overwritten by the next seal | clear |
| A failing `set_verifier` records nothing, not even ids and contact | clear (spec: one statement after the apply) |
| `confirm` sets `live_password_version = version` when applied, without a "never lower" guard; concurrent confirms of one server are not expected (one receiver, one run loop) | unclear |
| `confirmed` returns `bool` (promoted now); `KeyRefresh` is built by the run loop (AZ-4521) from `ReceivedBundle` and the answer | unclear (no shape given in the contract) |
| A pending version without its file (a cut during promotion) counts as promoted on the next "live" for it | clear |
| Malformed extra bytes: 04 has already installed (genuine, anchored) keys; 21's state stays | clear (D19 "what goes wrong") |
| The re-confirm at start uses the running keyring's ids (`load_and_verify`), which the receiver does not hold | for AZ-4521 |
| `scram_verifier` is public so tests (and AZ-4518) can check a verifier against a password | clear |

Spec "Precise behaviour" and `ports.md` "Key delivery" were corrected where they differed: `NotFound` from the staging statement, version below 1, nothing recorded on a failed `set_verifier`, the receiver's file order and API, and malformed extra bytes leaving 04's installed keys in place (they said "nothing changes").
