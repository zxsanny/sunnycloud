# Cumulative review 167-170: fix worker notes (components 21, 11, 04, 16 web)

Fixes of the independent review of batches 167 (removal, AZ-4514), 168 (repair, AZ-4515), 169 (data server routes, AZ-4516) and 170 (admin Data servers tab, AZ-4530). Each finding was checked against the code first. Rust tests ran on the local PostgreSQL 18 (`sunnycloud-pg18`), with real 04 volumes and keyrings. Each new test was run against the code before the fix and failed there; F2's 21 and 11 tests could not even compile before it, because the method and the route did not exist.

## Per finding

1. **F1 (High): a repair offer whose decision failed never finished.** Held. A failed `complete` keeps `<root>/<ds>/<blob>.part` at full length. The next opening empty piece got `Staged { received: stored_len }`, and the sender refused that answer as "answered past its end". Fixed on both sides:
   - **Main server** (`src/components/21_data_server/src/copy/intake.rs`): when the staged length equals `stored_len` (and `stored_len > 0`), `offer_piece` runs the decision again, whatever the offset. This happens under the one-piece-at-a-time claim, so the opening piece alone settles it.
   - **Sender** (`src/components/21_data_server/src/copy/repair.rs`): `send` sends an empty piece at `offset == stored_len` when told every byte is staged. Only `received > stored_len` is an error now. As a side effect, an offer of `stored_len == 0` can no longer underflow the range end.
   - Tests in `tests/repair/decision.rs`:
     - `after_a_failed_decision_the_opening_piece_of_the_next_pass_repairs_the_file` (04's `offer` fails once through a double; the next pass ends in `Repaired` with one empty piece sent; audit row present; nothing staged).
     - `a_sender_told_every_byte_is_staged_asks_for_the_decision_with_an_empty_piece_at_the_end`. The test link answers the probe with the full length, as a main server without the intake fix would. Test-link flag: `LinkState::probe_answered_staged` in `tests/copy/link.rs`.
2. **F3 (Medium): the install and its audit row ran inside the request.** Held. The record read, 04's `offer`, the drop of the staged file and the audit row now live in an inner `Decider` (`Arc`). `MainRepairIntake::decide` runs `Decider::complete` in `tokio::spawn`, and the request awaits the handle. A join error is logged (`log_error!`, ids only) and mapped to `Unexpected`. No change in 11. File: `src/copy/intake.rs`. Test: `decision::a_request_dropped_while_the_main_server_decides_still_installs_and_audits_the_repair` (the request task is aborted while 04's `offer` is held; after release, the file is installed and unmarked, the `blob_repaired` row is written and nothing stays staged).
3. **F2 (High, Spec-Gap): the key gate did not show a new key on open.** Held: the tab started from the newest key some server had confirmed, and could show a green "confirmed" banner for an older key.
   - **Port read.** The only existing read of the loaded ids is `MasterKeyring::load_and_verify`, a port `MainKeyDelivery` does not hold. Adding it would make `MainKeyDelivery::new` take 8 arguments, which fails clippy `too_many_arguments` under `-D warnings`. So 04's `KeyringTransfer` (which `MainKeyDelivery` already holds) gains `fn loaded_ring(&self) -> Option<Keyring>`: the ids of the ring loaded now, no key material, no I/O. Files: `src/contracts/src/blobstore/keys.rs`, `src/components/04_blobstore/src/keyring/transfer.rs`.
   - **Gate method.** `KeyDelivery::newest_gate()` is the gate of the newest id of that ring (`Unexpected` when no ring is loaded). Files: `src/contracts/src/data_server/keys.rs`, `src/components/21_data_server/src/delivery/mod.rs`. Test doubles updated: `src/start_check.rs` and the 11 harness `tests/it/harness/data_servers.rs`.
   - **Route.** `GET /api/v1/admin/master-keys/newest/data-server-gate`, Admin class, no body (`registry/data_server/mod.rs`, `admin.rs::newest_gate`). The literal `newest` is routed before `{key}` (matchit 0.8), and the precedent is `key-bundles/current`. The matrix sample is in `tests/it/matrices/samples_data_server.rs`.
   - **OpenAPI.** The snapshot was regenerated with the documented command: `cargo build -p sunnycloud-server`, then `bun run gen:api --refresh ../target/debug/sunnycloud`. The trailing newline of the committed snapshot was kept. `src/web/openapi/openapi.json` equals `openapi_diff print`, and the drift check passes. `src/web/src/lib/api/generated/schema.d.ts` was regenerated.
   - **Web.** `DataServerGate.svelte` reads the newest gate on open and after a list change, and fills the key field from the answer. A typed key id is read by id, and an empty check goes back to the newest key. The override uses the key of the gate on screen. `highestConfirmedKey` (the guess) and its unit test are removed. The client call is `api.getAdminNewestDataServerGate()`, and the kit gains `NEWEST_URL`.
   - **Tests:**
     - 21: `key_delivery::gate::the_newest_gate_names_the_servers_missing_the_newest_key_of_the_main_ring_although_none_confirmed_it`.
     - 04: `keyring::transfer_reload::the_loaded_ring_names_the_ids_of_the_running_ring_and_nothing_before_a_load`.
     - 11: `dataserver::admin::the_newest_key_gate_is_read_without_naming_a_key_and_never_taken_for_a_key_id`, plus the newest route added to the admin-only check `only_an_admin_session_opens_the_admin_data_server_routes`.
     - Web (`AdminPage.dataServerActions.test.ts`): `names every server missing a new key that no data server has confirmed yet` and `says no key is confirmed when the gate of the newest key could not be read`. The AC-4 tests now stub the newest route, and all 7 of them fail against the old component.
   - Docs: `contracts/21_data_server/ports.md` 1.6.0 and `contracts/04_blobstore/keyring-transfer.md` 2.1.0. The backlog note `data-server-gate-waiting-key-id.md` moved to `_docs/02_tasks/done/` with a "Fixed" line.
4. **F6 (Low, Spec-Gap): join bodies over 16 KiB get an uncounted 413.** Held, only for a body that declares `Content-Length` over 16 KiB. A chunked body is still cut at 4 KiB by the route and gets the counted 403. **Not fixed.** The limit layer answers 413 before the route runs, and every body class is at least 16 KiB except `None` (0). Fixing it needs either a new body class that skips the declared-length 413, or a per-route refusal hook from the limit layer into the data server ports. Neither is small. The gap is now named in `ports.md` (join route row). The 413 is still counted, but in `body_limit_exceeded`.
5. **F7 (Low): OpenAPI advertised `upgrade_required` on data server routes.** Held. `AuthClass::DataServer` now implies only `Forbidden`; `Worker` keeps `UpgradeRequired`. File: `src/components/11_http_api/src/registry/classes.rs`. The snapshot was regenerated: 6 data server operations lost their 426. Test: `registry::declarations::a_data_server_operation_advertises_no_upgrade_required_and_a_worker_operation_does` (fails on the old classes).
6. **F8 (Low): dead code.** Held. `#[allow(dead_code)] fn unused` and the `malformed` import are deleted from `registry/data_server/handlers.rs`. There is no behaviour to test; clippy `-D warnings` shows nothing else needed them.
7. **F4 (comment only).** `src/components/11_http_api/src/services.rs`: 12 always wires the data server ports on the main server; only the data server role is optional (AZ-4521). Nothing is wired in 12.

## Checks

- `cargo test --locked`:
  - `-p sunnycloud-data-server`: 106 passed.
  - `-p sunnycloud-http-api`: 543 passed.
  - `-p contracts`: 8 passed.
  - `-p sunnycloud-blobstore --test keyring`: 39 passed.
- `cargo clippy --locked -p contracts -p sunnycloud-blobstore -p sunnycloud-data-server -p sunnycloud-http-api --all-targets -- -D warnings`: clean.
- `rustfmt --edition 2024` on the changed files only.
- Web:
  - vitest on `dataServers.test.ts`, `AdminPage.dataServers.test.ts` and `AdminPage.dataServerActions.test.ts`: 35 passed. `tests/openapi-drift.test.ts`: 4 passed.
  - `bun run typecheck` (svelte-check): 0 errors, 0 warnings.
  - eslint and prettier on the changed files: clean.
  - `scripts/openapi-drift.mjs`: equal.

## For later tasks

- **AZ-4521 (wiring).** `MainKeyDelivery::new` is unchanged. The `transfer` it takes must be the main server's loaded 04 `MasterKeyring`, because `newest_gate` reads its `loaded_ring`. 12 wires `DataServerServices` on every main server, not only when a data server is configured.
- **Any other `KeyringTransfer` or `KeyDelivery` implementer** (a future double) implements `loaded_ring` and `newest_gate`.
- **The HTTP `CopyLink` (data server side).** It must pass an empty piece at `offset == stored_len` through like any other piece; the route already accepts it. It must treat only `received > stored_len` as an error.
- **The join route gap of AZ-4516 AC-6 (F6) stays open.** Whoever touches the limit layer next can close it with a per-route refusal hook.
