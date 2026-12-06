# Batch 165, AZ-4511 worker notes (data server enrolment and tokens)

Component 21 already had key delivery (AZ-4540). This task adds the main server's enrolment and authentication and the data server's credentials folder. Paths are relative to `src/components/21_data_server/` unless given in full.

## What was built, per AC

| AC | Built | Where |
|---|---|---|
| AC-1 | `MainEnrolment::add` (join code, hash, expiry, audit) and `join` (key check, code read, epoch, `ReplicationAccess::create`, one enrolling statement with its audit row) | `src/enrolment/mod.rs`, `src/enrolment/repo.rs` (`ADD`, `FIND_CODE`, `ENROL`) |
| AC-2 | One `JoinRefused` for unknown, used, expired, revoked code and a refused key; counter `data_server_join_refusals_total` | `src/enrolment/mod.rs` (`refused`, `EnrolmentMetrics`) |
| AC-3 | `MainAuthenticator::authenticate`: own prefix, lookup of token or pending hash, constant-time compare, one `Forbidden` | `src/enrolment/auth.rs` (`decide`), `src/credential.rs` |
| AC-4 | Rotation: request recorded; mint on contact, pending hash only, promotion at first use | `src/enrolment/repo.rs` (`ROTATE`, `MINT`, `PROMOTE`), `src/enrolment/auth.rs` |
| AC-5 | Revoke: row, credentials and pending verifier cleared, audited; then `ReplicationAccess::remove` | `src/enrolment/repo.rs` (`REVOKE`), `src/enrolment/mod.rs` |
| AC-6 | `epoch_at_enrol` from 05's `EpochAdmin`; refused when below the current database epoch | `src/enrolment/mod.rs` (`join`), `src/enrolment/auth.rs` |
| AC-7 | 07's admin rule (session principal with `Role::Admin`, or the operator), shared with key delivery | `src/admin.rs` (moved from `src/delivery/mod.rs`) |
| - | Data server role: key pair through 04, seed, id and token kept owner-only | `src/credentials.rs`, `src/owner_files.rs` (file helpers moved out of `src/receiver/state.rs`) |

## Tests

Real PostgreSQL 18 (`sc_testdb`), manual clock, real 04 keyring for key pairs and the key check, a recording `ReplicationAccess` double and a settable epoch standing for 05's (`tests/enrolment/support.rs`).

| AC | Test | Outcome |
|---|---|---|
| AC-1 | `join::a_fresh_join_code_enrols_once_with_hashes_only_and_every_step_audited` | one join, second refused; hashes only (no raw value in any column); epoch, login stored; listed with enrolment date; 2 audit rows; one `create` |
| AC-2 | `join::used_expired_revoked_and_wrong_codes_and_a_refused_key_get_one_answer_and_are_counted` | 6 refusals alike, counted 6, nothing enrolled; a code inside its expiry still works |
| AC-1 | `join::a_failed_replication_login_leaves_the_code_waiting_and_usable` | `Unexpected`, then the retry enrols |
| AC-3 | `auth::only_its_own_token_is_accepted_among_seven_kinds_of_credential` | own token accepted, join code, session, device token, worker token, unknown, empty refused alike; last contact stored |
| AC-4 | `auth::a_rotation_hands_out_a_new_token_and_the_old_one_stops_at_its_first_use` | minted, minted again while unused, promoted; old and lost tokens refused |
| AC-5 | `auth::revoking_refuses_the_token_at_once_and_asks_to_remove_replication_leaving_others_alone` | token and pending token refused at the revoke's return, `remove` requested before it returns, other server accepted, pending verifier cleared |
| AC-6 | `auth::enrolments_made_before_a_restore_of_an_older_database_are_refused` | revived revoked row and an older enrolment refused; one made after accepted |
| AC-7 | `admin::a_user_or_a_device_token_cannot_add_list_rotate_or_revoke_and_nothing_changes` | `Forbidden`, no row, no audit row |
| - | `admin::the_admin_lists_zero_or_more_data_servers_revoked_included` | empty list, then 3 states; `bundle_version` = confirmed version |
| - | `credentials::*` (2) | seed, id, token 0600, folder 0700; a new pair forgets the old enrolment |
| - | `enrolment_logs::enrolment_logs_and_debug_output_carry_no_join_code_token_or_key` | no code, token, rotated token or key in logs or `Debug` |
| unit | `enrolment::auth::tests::the_decision_follows_the_token_the_rotation_and_the_epoch`, `credential::tests::*`, `admin::tests::only_an_admin_session_or_the_operator_may_administer` | pass |

## Commands (from `src/` unless noted)

- `cargo clippy --locked -p sunnycloud-data-server --all-targets -- -D warnings`: exit 0
- `cargo test --locked -p sunnycloud-data-server --no-fail-fast`: 10 unit + 11 enrolment + 1 enrolment log + 20 key delivery + 1 key delivery log, all passed
- repo root `python3 scripts/ci/layering.py src`: 19 rules hold; `scripts/ci/check-db-gates.sh`: 5 of 5; `check-no-sql-now.sh`, `check-audit-sql.sh`: OK
- `Cargo.lock`: one edge (21 -> `sc_ids`), no new package. `rustfmt --edition 2024` on the changed Rust files only.

## Choices

| Choice | Clear / unclear |
|---|---|
| `TokenKind::Setup` as a stand-in label on the `RawToken`s (own prefixes `sc_dsj_`, `sc_dsv_`), because `sc_ids` (not in this task's files) has no data server kinds | unclear: needs two `TokenKind` variants in `src/shared/ids_hashing/src/token.rs`, then one line in `src/credential.rs` (`LABEL`) |
| A key the KEM refuses at `join` is `JoinRefused` and counted | unclear (contract names only codes for `JoinRefused`; no other client variant) |
| Invalid name at `add` (empty after trim, over 100 characters) is `Unexpected` | unclear (no variant; 11 should validate before calling) |
| Join code expiry: constructor setting, default 15 minutes | unclear (no typed config in 21; AZ-4521) |
| Database epoch from 05's `EpochAdmin::marker_status` (also reads the `.epoch` marker on each call) | clear for correctness; a marker read failure makes `authenticate` `Unexpected` |
| An enrolment without `epoch_at_enrol` is refused | clear (fail closed) |
| Lookup by hash in SQL, then constant-time compare of both stored hashes (as 01's refresh) | clear |
| Rotation request cleared at mint (not at promotion), so a request made after a mint is served next | clear |
| `last_contact_at` written on every accepted call (one row lock per request) | unclear (could be throttled if data server traffic makes it hot) |
| Revoke: row first, then `remove`; a failed `remove` is `Unexpected`, retry is `NotFound`, AZ-4518's sweep cleans | clear |
| Revoke of a waiting row is allowed and also calls `remove` (idempotent) | clear |
| `join` audit row has no actor (the data server is not a principal) | clear |
| Authentication refusals are logged, not counted | unclear (AC-2 counts join refusals only) |

## Needs a change outside this task's files

1. `sc_ids::TokenKind`: add the data server join code and token kinds (`sc_dsj_`, `sc_dsv_`).
2. Contract: AC-6 "listed as needing a new enrolment" cannot be shown; `DataServerView` needs a flag or `DataServerState` a variant. Not changed, as instructed.
3. Contract: an `EnrolmentError` variant for an invalid name (optional).
4. `_docs/02_document/deployment/observability.md`: the metric `data_server_join_refusals_total`.

## Notes for other tasks

- AZ-4521 (wiring): build `MainEnrolment::new(db, audit, clock, EnrolmentPorts { transfer, replication, epoch, metrics: Arc::new(EnrolmentMetrics::register(&metrics)?), join_code_ttl })` and `MainAuthenticator::new(db, clock, epoch)`; `epoch` is 05's `PgEpochAdmin`. Type the join code expiry. The data server's `join` = `DataServerCredentials::make_key_pair`, the link call, `keep_enrolment`; `secret()` feeds `KeyBundleReceiver::new`.
- AZ-4516 (routes): the join route is public; pass the code and the 1,216-byte key; `JoinRefused` must map to one answer. A bearer arrives as the text after `Bearer `.
- AZ-4518: `create` names come back from the port and are stored as given (must match `^[a-z0-9_]{1,63}$`); the sweep must remove logins whose row is not enrolled (join failed after `create`, or revoke's `remove` failed).
