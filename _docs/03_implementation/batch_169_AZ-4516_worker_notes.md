# Batch 169, AZ-4516 worker notes (the main server's routes for data servers)

Routes of component 11 for data servers and admins, the piece-wise repair offer in 21, and the deleting-account filter. Tests are in `src/components/11_http_api/tests/it/dataserver/` (it target, case IT-11-10 line of `it_cases.txt`) and `src/components/21_data_server/tests/`.

## What was built, per AC

| AC | Built | Tests |
|---|---|---|
| AC-1 | `AuthClass::DataServer`: bearer only, `DataServerAuthenticator::authenticate` before the body; every refusal one 403 | `credentials::every_credential_but_a_live_data_server_token_gets_the_same_403_on_every_route_and_no_port_runs`, `credentials::a_refused_piece_put_is_answered_without_reading_the_body`, `credentials::the_data_server_port_gets_only_the_authorization_bearer_and_never_a_cookie`, `credentials::the_data_server_comes_from_the_token_and_never_from_the_path_query_or_headers` |
| AC-2 | the class admits no other principal and no other credential opens it | `credentials::a_data_server_token_opens_no_user_admin_or_worker_route`, `registry::the_data_server_class_admits_nothing_any_other_class_admits`, `registry::data_server_routes_are_public_listener_routes_under_their_own_tree_and_no_other_class_uses_it` |
| AC-3 | one closed byte range (200, 206, 416); piece-wise offer, cut and resume | `routes::stored_bytes_are_served_whole_as_200_and_by_one_closed_range_as_206`, `routes::a_range_the_route_does_not_serve_is_416_before_the_port`, `pieces::a_piece_reaches_the_port_with_its_offset_length_and_bytes_and_the_answer_is_the_staged_length_or_the_decision`; 21: `repair::pieces::an_offer_cut_in_the_middle_resumes_from_the_bytes_the_main_server_holds`, `repair::pieces::a_piece_at_the_wrong_offset_is_answered_with_the_staged_length_and_stages_nothing`, `repair::pieces::an_offer_started_before_another_data_server_repaired_the_file_is_refused_when_it_ends` |
| AC-4 | every exchange is a request of the data server (the main server never opens one) | by construction of the routes; no test of its own |
| AC-5 | rotated token only in the header, never in a body or a log; join code and token only in the answer that hands them over | `rotated::neither_the_rotated_nor_the_presented_token_reaches_a_log_line`, `rotated::a_rotated_token_goes_out_in_the_header_of_the_request_that_minted_it_and_in_no_other_answer`, `join::the_token_and_the_code_appear_only_in_the_answer_that_hands_them_over`, `routes::a_port_failure_is_an_opaque_500_with_none_of_its_detail`, `admin::the_list_names_each_data_server_with_needs_new_enrolment_and_never_a_token_hash_or_key` |
| AC-6 | join route: oversized body refused before business work, refusals alike, counted | `join::a_refused_code_a_malformed_body_and_an_oversized_body_are_the_same_403`, `join::a_body_over_the_auth_class_limit_is_refused_by_the_limit_before_the_route_reads_it`, `join::a_good_exchange_answers_the_id_and_the_token_and_reaches_the_port_with_the_code_and_the_key` |
| AC-7 | admin routes: admin class only | `admin::only_an_admin_session_opens_the_admin_data_server_routes`, `admin::adding_a_data_server_answers_the_join_code_once_and_the_actor_is_the_admin`, `admin::rotating_and_revoking_are_204_and_an_unknown_data_server_is_the_one_404`, `admin::a_name_the_port_refuses_is_422_and_a_body_with_another_member_is_400`, `admin::the_key_gate_is_read_and_overridden_by_key_id` |
| Date | every answer has `Date` | `rotated::every_answer_of_a_data_server_route_carries_the_standard_date_header` |
| Wired or not | no ports wired: the same 403 everywhere | `unwired::without_data_server_ports_every_route_of_the_family_refuses_everyone_alike` |
| AC-58, AC-59, AC-64 | the parity, IDOR, CSRF, origin and plan matrices cover every new operation (the matrices know a "machine" route: internal or `DataServer` class, no case data needed for its reads); the OpenAPI changes are additive | `matrices::*`, `registry::declarations::*`, `registry::diff::*` |
| Item 3 | piece-wise offer in 21 | see AC-3; the batch 168 repair tests were moved to the new shape |
| Item 4 | files of an account being deleted are left out of `WANTED` and `HANDOUT` | `copy::source::files_of_an_account_being_deleted_are_neither_listed_nor_handed_out` |

## Routes (all under `/api/v1`)

| Method | Path | Class | Port call |
|---|---|---|---|
| POST | `/data-server-enrolments` | Public (Auth body; route cap 4096 bytes) | `DataServerEnrolment::join` |
| GET | `/data-server/key-bundles/current` | DataServer | `KeyDelivery::sealed_bundle` |
| PUT | `/data-server/key-bundles/{version}/confirmation` | DataServer | `KeyDelivery::confirm` |
| GET | `/data-server/wanted-blobs` | DataServer | `CopySource::wanted` |
| GET | `/data-server/stored-blobs/{blob_id}` | DataServer | `CopySource::open_stored` |
| GET | `/data-server/repair-needs` | DataServer | `CopySource::needs_repair` |
| PUT | `/data-server/repair-offers/{blob_id}/pieces/{offset}?stored_len=N` | DataServer (Piece body) | `RepairIntake::offer_piece` |
| POST | `/admin/data-servers` | Admin | `DataServerEnrolment::add` |
| GET | `/admin/data-servers` | Admin | `DataServerEnrolment::list` |
| POST | `/admin/data-servers/{id}/token-rotations` | Admin | `DataServerEnrolment::rotate` |
| DELETE | `/admin/data-servers/{id}` | Admin | `DataServerEnrolment::revoke` |
| GET | `/admin/master-keys/{key}/data-server-gate` | Admin | `KeyDelivery::gate` |
| PUT | `/admin/master-keys/{key}/data-server-gate-override` | Admin | `KeyDelivery::override_gate` |

Error mapping and the other rules: `contracts/21_data_server/ports.md` § HTTP side (AZ-4516).

## Files

- 11, source: `src/auth/{layer,mod}.rs`, `src/limits/plan.rs`, `src/port_error/{mod,data_server}.rs`, `src/registry/{classes,document,mod,mount}.rs`, `src/registry/data_server/{mod,hub,range,wire,handlers,join,admin}.rs`, `src/services.rs`, `src/server.rs`, `src/lib.rs`, `src/version/gate.rs`.
- 11, tests: `tests/it/dataserver/*`, `tests/it/harness/{data_servers,mod,router_server,script}.rs`, `tests/it/matrices/*` (`samples_data_server.rs` is new), `tests/it/limits/{declared,support}.rs`, `tests/it/registry/declarations.rs`, `tests/it/version/support.rs`, `tests/it/main.rs`, `tests/it_cases.txt`.
- 21: `src/copy/{intake,link,repair,settings,source_repo}.rs`, `src/enrolment/mod.rs`; tests `tests/copy/*`, `tests/repair/*` (`pieces.rs` is new).
- contracts: `src/data_server/{main_role,mod}.rs`, `src/lib.rs` (`PieceOutcome`, `MAX_COPY_PIECE`, `RepairIntake::offer_piece`, `DataServerEnrolment::note_refused_join`).
- docs: `ports.md` (1.5.0), 11 `description.md` and `tests.md`, 21 `description.md`, `observability.md`.

## Decisions to know

- **Ports are not in `ApiServices`.** `src/server/src/root/api.rs` builds `ApiServices` as a struct literal and that crate was off limits, so the data server ports are a separate `DataServerServices` set with `HttpServer::with_data_servers`. The routes are always in the registry and the OpenAPI document; without the ports every one of them answers the same 403. AZ-4521 calls `with_data_servers`.
- `NotEligible` is 412 `precondition_failed` (no new `sc_error` code was possible).
- The 206 `Content-Range` is `bytes a-b/*` with the requested end: the port reports no total size. A range past the end of the file therefore names the requested end, not the real one. Only one closed range is served; an open end, a suffix, several ranges and other units are 416.
- A body over 16 KiB at the join route is a 413 of the Auth body limit and is not counted in `data_server_join_refusals_total`. Everything the route reads (up to 4096 bytes) is counted when refused.
- Join refusals are counted through the new port method `note_refused_join`, so the metric stays registered once, in 21.

## Not done, and why

- The status report route: its business port comes with AZ-4520, which waits for AZ-4518.
- The replication tunnel (AZ-4518), the admin page (AZ-4530), the composition (AZ-4521): out of scope.
- `src/web/openapi/openapi.json` and the generated web client are outside this task's paths and now differ from 11's document: regenerate with `openapi_diff print` and `bun run gen:api`.
- The release fixture (`tests/fixtures/openapi_release.json`) was not touched. `openapi_diff diff` against it reports 12 BREAKING lines for `GET /changes`, `POST /nodes` and `GET /nodes/{id}`; none involves a data server route (changes from before this task, not checked against git history).

## Notes for the next tasks

- **AZ-4518 (tunnel)**: add the route under `/api/v1/data-server/` with `AuthClass::DataServer`; the class, `Caller` extractor and `Hub::ports` (403 when unwired) are in `registry/data_server/hub.rs`. The matrices treat a DataServer-class route as a machine route; a new case needs a sample in `tests/it/matrices/samples_data_server.rs` and, for a new state-changing port method, an owner in `STATE_CHANGING_PORT_METHODS`.
- **AZ-4520 (status report)**: add the business port to `DataServerServices` and the route beside the others in `registry/data_server/`. The data server id comes from `Caller`, never from the body.
- **AZ-4521 (composition)**: build `DataServerServices` and call `HttpServer::with_data_servers`; give `MainRepairIntake::new` a staging root of the main server's own (owner-only, apart from every blob volume). Staged `<id>/<blob>.part` files of offers that never finish stay on disk: add a sweep (an enrolled data server can also stage up to the `stored_len` it claims for a file that is eligible, so the staging root needs a size look and a sweep of old parts). Wire the data server side with `CopySettings::piece_size` (default 64 MiB, below the proxy limit).
- **AZ-4530 (admin page)**: the admin list answer has `needs_new_enrolment` per data server; the join code is only in the `POST /admin/data-servers` answer; `InvalidName` is a 422 `invalid_name`; rotate, revoke are 204; the gate read and override are by master key id.
