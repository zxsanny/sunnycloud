# Review: identity, http-api, media jobs, vault service, server binaries (read-only)

Scope: `src/components/01_identity`, `11_http_api`, `08_media_jobs`, `20_vault_service`, and `src/server/tests` without `pipeline_*` and `janitor_*`.
Method: read the test bodies and doc comments, compared them across layers, and used `run2_times.txt` for seconds (inflated by load; for ranking only; a "database clone" costs about 0.8 to 1.3 s of that time per DB test). Nothing was run or edited.

Reading guide for the verdict column: REMOVE = candidate for deletion, needs owner approval (waiver line per `gap-decisions.md` Round 4). MERGE = table-driven merge that keeps every assertion, allowed without approval. UNSURE = not proposed, listed in section 5. KEEP = no finding.

Seconds below are summed per-test wall times, not CPU or wall time of the run (nextest runs in parallel).

Important find before the tables: Round 4 of `gap-decisions.md` already WAIVED PT-01-1, PT-08-1, PT-08-2 and PT-12-2 ("Performance budgets measured only on reference hardware ... Functional behaviour of each AC stays tested"), but the Rust cases for these ids were not deleted and still run: `01_identity/tests/hot_path.rs` (2.4 s), `08_media_jobs/tests/media_perf/*` (3 tests, 10.5 s), `08_media_jobs/tests/media/plans.rs`, `queue_plan.rs`, the 100,000-row probe in `thumb_states.rs` and the index test in `system_scope_repo.rs` (about 28 s), and `server/tests/scheduler_overhead.rs` (19.2 s). That is about 62 s of waived-perf work still in the run.

## Per-binary table

### 01_identity (crate sunnycloud-identity)

| binary | tests | seconds | verdict |
|---|---:|---:|---|
| sunnycloud-identity::account_admin | 5 | 2.4 | KEEP |
| sunnycloud-identity::abuse_limits | 4 | 2.5 | KEEP |
| sunnycloud-identity::account_creation | 7 | 5.2 | KEEP |
| sunnycloud-identity::account_creation_audit | 2 | 1.5 | KEEP |
| sunnycloud-identity::account_creation_email | 4 | 3.2 | KEEP |
| sunnycloud-identity::account_finalize | 4 | 3.2 | KEEP |
| sunnycloud-identity::account_guard | 5 | 4.8 | KEEP |
| sunnycloud-identity::account_lock_deleting | 3 | 2.6 | KEEP |
| sunnycloud-identity::account_profile | 2 | 1.7 | KEEP |
| sunnycloud-identity::authenticator | 6 | 6.3 | REMOVE 1 (R-I4) |
| sunnycloud-identity::admin_reset | 6 | 6.1 | KEEP |
| sunnycloud-identity::config | 8 | 0.1 | KEEP |
| sunnycloud-identity::config_apple | 5 | 0.0 | MERGE 5 -> 3 (M-I10) |
| sunnycloud-identity::config_ceilings | 3 | 0.0 | MERGE 3 -> 1 (M-I10) |
| sunnycloud-identity::config_providers_loader | 5 | 0.0 | MERGE 5 -> 2 (M-I10) |
| sunnycloud-identity::config_providers_partial | 6 | 0.0 | MERGE 6 -> 2 (M-I10) |
| sunnycloud-identity::config_public_url | 8 | 0.1 | MERGE 8 -> 2 (M-I10) |
| sunnycloud-identity::apple_negative | 8 | 10.4 | collapse 3 worlds in 1 test (M-I7) |
| sunnycloud-identity::apple_sign_in | 5 | 6.2 | KEEP |
| sunnycloud-identity::constraints | 13 | 15.5 | MERGE 13 -> 1 (M-I1) |
| sunnycloud-identity::device_approval | 6 | 7.5 | KEEP |
| sunnycloud-identity::cross_account | 2 | 2.8 | KEEP |
| sunnycloud-identity::device_binding | 3 | 3.9 | KEEP |
| sunnycloud-identity::geoip | 7 | 1.2 | UNSURE (maxminddb reader; ours: private/missing rules) |
| sunnycloud-identity::device_manage | 4 | 5.1 | KEEP |
| sunnycloud-identity::device_poll | 5 | 6.5 | KEEP |
| sunnycloud-identity::device_request | 3 | 3.8 | KEEP |
| sunnycloud-identity::doctor | 6 | 7.9 | UNSURE (overlaps src/doctor.rs unit tests) |
| sunnycloud-identity::first_admin | 1 | 1.4 | KEEP |
| sunnycloud-identity::harness | 9 | 11.9 | REMOVE all 9 (R-I1) |
| sunnycloud-identity::foreign_credentials | 1 | 1.4 | KEEP |
| sunnycloud-identity::identity_audit | 2 | 2.7 | KEEP |
| sunnycloud-identity::invites | 6 | 8.7 | KEEP |
| sunnycloud-identity::janitor | 5 | 6.9 | KEEP |
| sunnycloud-identity::migration | 2 | 3.1 | REMOVE both (R-I2) |
| sunnycloud-identity::mobile_code | 10 | 13.9 | MERGE 4 -> 1 (M-I8) |
| sunnycloud-identity::hot_path | 1 | 2.4 | REMOVE (waived PT-01-1) (R-I6) |
| sunnycloud-identity::provider_link | 5 | 6.5 | KEEP |
| sunnycloud-identity::revocation | 5 | 6.7 | MERGE 5 -> 1 (M-I2) |
| sunnycloud-identity::account_creation_race | 1 | 8.5 | KEEP; AC-75 demands 200 iterations (section 4) |
| sunnycloud-identity::rls | 6 | 7.6 | REMOVE 3 (R-I5), MERGE 3 -> 1 (M-I3) |
| sunnycloud-identity::scopes | 4 | 5.4 | REMOVE 2 (R-I3), 2 unsure |
| sunnycloud-identity::session_manage | 8 | 10.2 | KEEP |
| sunnycloud-identity::session_refresh | 11 | 13.4 | MERGE 4 -> 1 (M-I4) |
| sunnycloud-identity::setup_token | 7 | 9.1 | KEEP |
| sunnycloud-identity::sign_in_begin | 8 | 9.6 | MERGE 4 -> 1 (M-I5) |
| sunnycloud-identity::sign_in_complete | 7 | 8.5 | KEEP |
| sunnycloud-identity::sign_in_limits | 3 | 3.7 | KEEP |
| sunnycloud-identity::sign_in_negative | 11 | 13.1 | MERGE cases 6-8 3 -> 1 (M-I6) |
| sunnycloud-identity::sign_in_outbound | 5 | 6.6 | MERGE 2 stall tests -> 1 (M-I9) |
| sunnycloud-identity::token_kinds | 2 | 2.5 | KEEP |
| sunnycloud-identity::token_storage | 2 | 5.0 | KEEP; AC-4 demands 100 tokens (section 4) |
| **total** | **267** | **279.5** | |

### 11_http_api (sunnycloud-http-api)

| group | tests | seconds | verdict |
|---|---:|---:|---|
| it/abuse | 4 | 4.2 | REMOVE all 4 (hyper/h2 flood and header limits) (R-H4) |
| it/auth | 17 | 0.3 | KEEP |
| it/cap | 1 | 0.1 | KEEP |
| it/content | 11 | 0.2 | KEEP |
| it/csrf | 14 | 0.4 | KEEP |
| it/datapath | 34 | 2.6 | KEEP |
| it/doctor | 8 | 0.2 | KEEP |
| it/errors | 21 | 0.3 | KEEP |
| it/h2_settings | 2 | 0.1 | REMOVE both (h2 SETTINGS on the wire) (R-H4) |
| it/harness_scripting | 3 | 0.0 | REMOVE all 3 (tests of the test stubs) (R-H1) |
| it/identity | 62 | 2.9 | REMOVE registry.rs:298 (dup of declarations.rs:65) (R-H5); rest KEEP |
| it/keepalive | 2 | 2.9 | REMOVE both (h2 ping keepalive of hyper) (R-H4) |
| it/lifecycle | 6 | 0.2 | REMOVE 2 (dups of accept.rs unit and parity.rs) (R-H5); rest KEEP |
| it/limits | 15 | 8.6 | KEEP (long_polls_and_downloads 6.0 s is real-time: section 4) |
| it/matrices/coverage | 6 | 0.3 | REMOVE 5 tooling self-tests + 1 ignored (R-H2); keep the registry coverage guard |
| it/matrices/csrf | 4 | 0.3 | KEEP |
| it/matrices/idor | 3 | 0.3 | KEEP |
| it/matrices/vault | 3 | 0.3 | KEEP |
| it/middleware | 12 | 1.2 | REMOVE client_ip 3 (dup of unit + devices.rs) (R-H5); rest KEEP |
| it/ops | 7 | 2.2 | KEEP (one 2.0 s real wait: section 4) |
| it/ops_metrics | 1 | 0.1 | KEEP |
| it/realtime | 26 | 4.6 | KEEP |
| it/registry | 58 | 1.7 | REMOVE oas_validator self-test 1 (R-H3); MERGE diff.rs 10 -> 1 (M-H1); rest KEEP |
| it/sharing | 41 | 1.5 | KEEP |
| it/shutdown | 4 | 5.2 | MERGE downloads h1/h2 2 -> 1 (M-H2, wall time only) |
| it/vault | 10 | 0.4 | KEEP |
| it/version | 23 | 0.7 | KEEP |
| it/worker | 19 | 0.7 | KEEP |
| sunnycloud-http-api | 112 | 1.5 | KEEP |
| sunnycloud-http-api::auth_before_body | 1 | 0.3 | KEEP |
| **total** | **530** | **44.3** | |

### 08_media_jobs (crate media-api)

| group | tests | seconds | verdict |
|---|---:|---:|---|
| accept_faults | 3 | 3.7 | KEEP |
| accept_input | 3 | 12.9 | KEEP; 12 MiB fixture could shrink (section 4) |
| accept_once | 4 | 8.7 | KEEP |
| accept_refuse | 4 | 10.2 | KEEP |
| accept_store | 2 | 5.7 | KEEP |
| admin_health | 2 | 4.4 | KEEP |
| config | 9 | 0.5 | MERGE 4 -> 2 (M-M8) |
| derived_open | 4 | 8.9 | KEEP |
| effect_plan | 5 | 7.4 | KEEP |
| effect_priority | 2 | 2.5 | MERGE 2 -> 1 (M-M5) |
| effect_rollback | 2 | 2.5 | KEEP |
| effect_shared | 1 | 1.4 | KEEP |
| effect_skip | 5 | 7.0 | MERGE 5 -> 1 (M-M4) |
| erase_hook | 3 | 4.9 | KEEP |
| errors | 4 | 0.0 | MERGE 4 -> 1 (M-M7) |
| hostile_outputs | 4 | 5.6 | MERGE 4 -> 1 (M-M6) |
| janitors | 2 | 2.5 | KEEP |
| keys | 7 | 7.2 | MERGE 7 -> 1 (M-M1) |
| media_perf | 3 | 10.5 | REMOVE all 3 (waived PT-08-1/2) (R-M2) |
| metrics_scrape | 1 | 1.2 | KEEP |
| migration | 6 | 6.1 | REMOVE all 6 (Postgres DDL shape) (R-M1) |
| obsolete | 4 | 4.9 | KEEP |
| plans | 3 | 11.4 | REMOVE all 3 (EXPLAIN on 100,000 seeded rows; waived PT-08-1) (R-M2) |
| queue_claim | 6 | 6.6 | KEEP (it already proves priority order; see R-M2 deep-queue dup) |
| queue_enqueue | 4 | 3.5 | KEEP |
| queue_fail | 4 | 3.6 | MERGE 2 -> 1 (M-M3) |
| queue_lease | 7 | 8.9 | KEEP |
| queue_maint | 5 | 6.4 | KEEP |
| queue_plan | 2 | 7.2 | REMOVE both (R-M2) |
| rls | 8 | 8.8 | REMOVE 2 (Postgres privileges) (R-M3); MERGE 4 -> 1 (M-M2) |
| system_scope_repo | 2 | 5.0 | REMOVE the index test (R-M2) |
| thumb_announce | 4 | 4.9 | KEEP |
| thumb_states | 4 | 9.2 | REMOVE the 100,000-row index test (R-M2) |
| worker_auth_log | 1 | 0.0 | KEEP |
| worker_facade | 3 | 4.4 | KEEP |
| worker_rotation | 1 | 0.0 | KEEP |
| worker_status | 2 | 2.7 | KEEP |
| **total** | **136** | **201.4** | |

### 20_vault_service (sunnycloud-vault-service)

| group | tests | seconds | verdict |
|---|---:|---:|---|
| config | 5 | 0.0 | MERGE 3 -> 1 (M-V4) |
| lifecycle | 6 | 4.5 | MERGE 2 -> 1 (M-V3) |
| rls | 7 | 5.6 | REMOVE 1 (R-V2); MERGE 5 -> 2 (M-V1) |
| schema | 8 | 7.5 | REMOVE 7 (R-V1); 1 unsure |
| service_header | 7 | 7.5 | MERGE 4 -> 2 (M-V2) |
| service_purge | 1 | 1.1 | KEEP |
| service_race | 1 | 1.1 | KEEP; AC-5 names 50 racers |
| service_root | 6 | 6.7 | MERGE 3 -> 1 (M-V5) |
| service_root_race | 2 | 2.4 | KEEP |
| service_unlock_failure | 2 | 2.0 | KEEP |
| **total** | **45** | **38.4** | |

### server/tests (no pipeline_*, janitor_*)

| group | tests | seconds | verdict |
|---|---:|---:|---|
| api_services | 4 | 3.4 | REMOVE all 4 (R-S2; wiring) |
| audit_export | 2 | 1.4 | KEEP |
| binary | 4 | 0.1 | REMOVE all 4 (R-S5) |
| cli_suite | 14 | 2.7 | REMOVE coverage_map 1 + one_operation 3 (R-S1); rest KEEP |
| command_config | 14 | 0.1 | KEEP |
| command_log | 3 | 0.0 | KEEP |
| command_tree | 5 | 0.2 | KEEP |
| composition_root | 13 | 12.5 | REMOVE all 13 (R-S2; wiring) |
| composition_scheduling | 6 | 13.3 | UNSURE (readiness with real DB, one 8.8 s test) |
| config_binary | 10 | 15.2 | REMOVE all 10 (R-S4) |
| confirmation | 5 | 0.1 | KEEP |
| crate_graph | 19 | 1.8 | REMOVE all 19 (R-S1) |
| dev_seed_commands | 3 | 0.0 | KEEP |
| doctor_command | 7 | 0.1 | KEEP |
| doctor_findings | 7 | 4.0 | KEEP |
| doctor_preflight | 4 | 0.1 | UNSURE (binary-level duplicate of command_config + doctor_command) |
| exit_codes | 8 | 0.1 | KEEP |
| gc_command | 1 | 0.8 | KEEP |
| healthcheck_ops_addr | 4 | 0.2 | UNSURE |
| identity_commands | 8 | 0.1 | KEEP |
| key_commands | 8 | 4.9 | REMOVE 1 (R-S5); 4.8 s real-time test in section 4 |
| lazy_context | 7 | 0.1 | UNSURE (generic DI container) |
| local_commands | 5 | 0.2 | KEEP |
| maintenance_commands | 9 | 0.1 | REMOVE 1 (R-S5) |
| media_commands | 4 | 0.1 | KEEP |
| migrate | 9 | 8.0 | UNSURE (infra: Migrator over the real binary) |
| migrate_interrupted | 2 | 2.6 | UNSURE (infra) |
| rewrap_sigint | 1 | 0.4 | UNSURE |
| scheduler_overhead | 1 | 19.2 | REMOVE (waived PT-12-2) (R-S3) |
| scrub_commands | 7 | 2.6 | KEEP |
| scrub_sigint | 1 | 0.4 | UNSURE |
| secret_once | 4 | 0.1 | KEEP |
| serve_logs | 1 | 1.7 | UNSURE (binary-level) |
| serve_setup_token | 4 | 3.2 | UNSURE (3 of 4 duplicate identity setup_token.rs) |
| serve_start | 11 | 5.7 | UNSURE (binary-level) |
| serve_stop | 3 | 7.6 | UNSURE (binary-level) |
| server_info_version | 2 | 0.0 | KEEP |
| sigint | 1 | 1.2 | UNSURE |
| source_hygiene | 2 | 0.4 | REMOVE both (R-S1) |
| test_clock_serve | 2 | 0.6 | UNSURE |
| user_commands | 9 | 0.1 | KEEP |
| vault_http | 1 | 0.4 | KEEP |
| wasm_split | 2 | 0.2 | REMOVE both (R-S1) |
| wiring_flows | 7 | 0.2 | REMOVE all 7 (R-S1) |
| **total** | **244** | **116.5** | |

Notes on the tables: `sunnycloud-identity` also has 52 in-crate unit tests (0.4 s) and `media-api` 30 (0.8 s); no finding on them. The `sunnycloud-http-api` group row without `it/` is its 112 unit tests (1.5 s). `run2_times.txt` lists `plans::the_per_account_queued_count_uses_the_queued_index` twice (last line is a repeat); counted once here.

## Section 1. Duplicate coverage (REMOVE candidates, owner approval)

"Extra" = what the removed test asserts that the proving test does not.

| # | Test proposed for removal (file:line, s) | Already proved by | Ids in doc comments | Left unproved if removed |
|---|---|---|---|---|
| D1 | `01_identity/tests/scopes.rs:90` `refused_scope_is_forbidden` (1.3 s) | `01_identity/src/scope.rs:75` `a_refused_scope_is_forbidden_not_unauthenticated` (unit); the device principal itself comes from `authenticator.rs:158` `live_session_and_device_give_a_principal` | AC-4 (IT-01-3, ST-01-4) | Nothing. Same `require(device, SessionOnly) == Forbidden`. |
| D2 | `scopes.rs:109` `foreign_bearers_never_give_a_principal_in_either_variant` (1.4 s) | `foreign_credentials.rs:21` (same four tokens: worker bearer, refresh token, login code, device code, each as session and as device credential) | ST-01-4 (AC-79, NFT-SEC-50) in both | Nothing. `foreign_credentials.rs` is a strict superset (real services mint the tokens, and it also asserts no row changes). |
| D3 | `11_http_api/tests/it/identity/registry.rs:298` `the_registry_with_these_groups_validates` | `it/registry/declarations.rs:65` `the_production_registry_and_the_sample_surface_validate` (same `validate(&production_routes())`); `datapath/registry.rs:230` and `sharing/registry.rs:230` assert it again inside bigger tests | E-21/c11 | Nothing (identical call, identical expected `Ok(())`). |
| D4 | `it/lifecycle.rs:96` `two_openapi_calls_return_identical_bytes` | `it/registry/parity.rs:141` `two_builds_of_the_document_are_byte_identical` (also builds two servers and compares `openapi()` to the document bytes) | E-21/c04 | Nothing. |
| D5 | `it/lifecycle.rs:114` `a_zero_connection_cap_is_refused_by_new` | `src/accept.rs:318` `a_zero_connection_cap_is_refused` (`config.check()` refuses 0) | E-21/c03 | Only that `HttpServer::new` calls `check()`. If the owner wants that line kept, keep this one and drop nothing else. |
| D6 | `it/middleware/client_ip.rs:7, :37, :62` (3 tests, 0.04 s) | `src/middleware/client_ip.rs` unit tests (9: trusted peer, outside range, empty list, IPv6, appended entry wins, later header line, malformed value, bad range, zero prefix) plus the full-stack proofs `it/identity/devices.rs:23` `a_grant_start_receives_the_forwarded_client_address...` and `:289` `a_peer_that_is_not_a_trusted_proxy_cannot_forge_the_requester_address` | E-21/c04, IT-11-9, NFT-SEC-07 | Nothing; the layer being mounted is shown by `devices.rs:23, :289`. |
| D7 | `server/tests/key_commands.rs:154` `rewrap_without_yes_on_a_non_tty_exits_3_and_calls_nothing` (0.01 s) and `maintenance_commands.rs:127` `epoch_bump_on_a_non_tty_without_yes_exits_3_and_makes_no_call` | `cli_suite/exit_rules.rs:113` `the_four_destructive_commands_need_yes_on_a_non_tty...` (rewrap, epoch-bump, user delete, migrate revert; text and `--json`; exit 3, no call, empty stdout; with `--yes` exit 0 and one call) and `confirmation.rs:28` | AZ-3797, AZ-3796, AC-5 | `key_commands.rs:154` also checks the scripted keyring got zero `verifies`; the table test checks "no business call". Everything else is the same. |
| D8 | `server/tests/binary.rs` (4 tests: `:18` version, `:26` json version, `a_destructive_command_without_yes_on_a_closed_stdin_exits_3` `:53`, `old_names_and_unknown_commands_exit_3`) | `local_commands.rs:62` (real binary, version without config), `command_tree.rs` old names and unknown command exit 3, `exit_rules.rs:113`, `server_info_version.rs` | none | Process-level exit codes and streams only; no business rule. |
| D9 | `server/tests/config_binary.rs` (10 tests, 15.2 s; two of them 10.0 s and 5.1 s because the real binary dials a closed port) | Pairs at library level in `command_config.rs`: `:129`<->`:279` (unknown variable), `:148`<->`:330` (plain secret), `:168`<->`:279` (retention above 90 d), `:187`<->`:238` (no provider), `:203`<->`:254` (three problems), `:228`<->`:195` (migrate secret), `:305`<->`:208` (every missing secret), `:262`<->`:317` (planted URL never printed), `:242`<->`:154` (valid config passes), `:277`<->`:166` and `migrate.rs` `migrate_needs_no_master_key` (migrate needs no provider or key) | AZ-3790 AC-2..5 | Process facts only: exit code 3, nothing listening, no DB connection. Exit-code mapping is proved by `exit_codes.rs` (`outcome_classes_and_failures_map_to_the_documented_codes`, `usage_and_configuration_errors_leave_stdout_empty_even_with_json`). |
| D10 | `08_media_jobs/tests/media/queue_plan.rs` `claims_on_the_deep_queue_return_the_interactive_job_with_the_earliest_due_time_first` (3.4 s) | `queue_claim.rs:22` `the_interactive_job_comes_first_then_bulk_in_due_order_and_lanes_stay_apart` (1.6 s) | PT-08-1 (AC-4 of the tables task), AC-2 | Only the 100,000-row depth, which is the waived PT-08-1. |
| D11 | `queue_plan.rs` `the_real_claim_statement_walks_the_claim_index...` (3.8 s) and `plans.rs` `the_claim_candidate_query_walks_the_claim_index...` (3.7 s) | Each other (both call `assert_claim_plan(image/video)`; one with a copy of the SQL, one through `explain_claim`) | AC-4, PT-08-1 | They are one check twice, and both are Postgres plan tests (section 3). |
| D12 | `20_vault_service/tests/vault/schema.rs:163` `a_second_vault_for_the_same_account_is_refused` and `:194` `deleting_the_root_folder_of_a_vault_removes_the_vault` | `service_root.rs:78, :96` (second vault is `VaultExists`, stores nothing) and `service_purge.rs:30` (real 02 delete and purge removes the vault, a new one can be created) | AC-1, AC-7, AC-8 (AZ-3923) | The unique key and the cascade as a raw database rule; the service tests show the same outcome through the product path. |
| D13 | `server/tests/serve_setup_token.rs` (3 of 4 tests: fresh install prints one token and stores only the hash; install with an account prints none; restart prints a new token) | `01_identity/tests/setup_token.rs:25, :74, :97, :155` (token creates one admin once; only the hash is stored; second `ensure` replaces; none once an account exists) | AZ-3654 AC-1, AC-4 | That the token is printed on stdout by the real binary. Put in section 5 as UNSURE, not counted in the totals. |
| D14 | "Default build has no vault": `server/tests/api_services.rs:137`, `crate_graph.rs:458`, `vault_http.rs` `v10::a_default_build_serves_no_vault_route` (real binary) | Each other; the last one is the only observable behaviour (no route) | AZ-3789 AC-6, AZ-3926 | `api_services.rs:137` and `crate_graph.rs:458` are removed under section 3 (wiring and crate shape); the route test stays. |
| D15 | `01_identity/tests/revocation.rs:103` (revoked session) and `:113` (disabled account) | `session_manage.rs:65` `revoke_and_revoke_all_turn_revalidate_false_within_the_cache_ttl` and `account_admin.rs:63` `disable_rolled_back_changes_nothing_and_committed_revokes_and_ends_access_within_the_cache_bound` (same "flips within `session_cache_ttl` + margin" loop, written through the real services) | AC-3 (IT-01-2) | Only that a fixture write, not a service write, flips it; same columns. Not counted as removal: handled by merge M-I2 instead. |

## Section 2. Table-driven merges (allowed without approval)

Count is tests removed by merging (n -> 1). Every assertion stays as a row. "DB" = tests that each pay a database clone.

| # | Group (file:lines) | Same Arrange / Act | n -> 1 | Tests saved | DB clones saved | Est. seconds saved |
|---|---|---|---:|---:|---:|---:|
| M-I1 | `01_identity/tests/constraints.rs:48-281` (13 tests, each `Fixture::new()` + two inserts + `violation(result)`) | one account, insert twice, compare SQLSTATE and constraint name; rows differ only by table, columns and expected constraint | 13 -> 1 | 12 | 12 | 14.3 |
| M-I2 | `revocation.rs:103-123` (4 `flips_within_the_bound` calls + `:127` gone-row test) | one helper, 4 account states (session revoked, device revoked, account disabled, deleting) | 5 -> 1 | 4 | 4 | 5.4 |
| M-I3 | `rls.rs:40, :60, :83` (`two_accounts()` each) | read as B / read A rows / read with no scope | 3 -> 1 | 2 | 2 | 2.6 |
| M-I4 | `session_refresh.rs:60, :92, :113, :324` (all: world + `refresh("a-refresh")`; assert pair authenticates, previous/current rows, old access dead, sealed successor) | one refresh, four assertion sets (the second-rotation step of `:60` runs last) | 4 -> 1 | 3 | 3 | 3.7 |
| M-I5 | `sign_in_begin.rs:18, :35, :61, :80` (bad provider, hostile return paths, foreign host, mobile without challenge; each "refused and `oauth_states` count 0") | one world, four requests, one final count | 4 -> 1 | 3 | 3 | 3.6 |
| M-I6 | `sign_in_negative.rs:197, :202, :207` cases 6-8 (all call `trusted_failure_for(change)`) | same helper, three mutations | 3 -> 1 | 2 | 2 | 2.4 |
| M-I7 | `apple_negative.rs:138` calls `trusted_failure_for` three times, so three worlds in one test | reuse one world for the three mutations | 1 -> 1 | 0 | 2 | 1.2 |
| M-I8 | `mobile_code.rs:238, :257, :278, :294` (expired, just-before-expiry, unknown, account disabled; each ends `rows == (0,0,0)` or exchange ok) | one short-lived world, four codes | 4 -> 1 | 3 | 3 | 4.2 |
| M-I9 | `sign_in_outbound.rs:71, :77` (stalling OIDC / stalling GitHub provider) | same arrange, provider kind differs; run both `join!`ed | 2 -> 1 | 1 | 1 | 1.2 |
| M-I10 | Identity config rules (no DB): `config_public_url.rs` 8 -> 2, `config_providers_partial.rs` 6 -> 2, `config_providers_loader.rs` 5 -> 2, `config_ceilings.rs` 3 -> 1, `config_apple.rs` 5 -> 3 (refusal rows vs start rows; same loader call, input and expected `Reason`) | refusals tables | 27 -> 10 | 17 | 0 | 0.1 |
| M-M1 | `08_media_jobs/tests/media/keys.rs:38-263` (7 constraint tests: unique job key, same content in two accounts, unique derived key, revision delete, generated lane, lane not writable, composite refs) | `Fixture::new()` + inserts, expected SQLSTATE | 7 -> 1 | 6 | 6 | 6.2 |
| M-M2 | `media/rls.rs:85, :98, :111, :143` (scoped reads) | one two-account fixture | 4 -> 1 | 3 | 3 | 3.2 |
| M-M3 | `queue_fail.rs:139, :163` (500-character bound, NUL stripped) | one failure report each | 2 -> 1 | 1 | 1 | 1.2 |
| M-M4 | `effect_skip.rs:9, :33, :54, :73, :94` (enqueue idempotence and skip when outputs exist) | one effect, distinct content hash per case | 5 -> 1 | 4 | 4 | 5.6 |
| M-M5 | `effect_priority.rs:14, :49` | one effect | 2 -> 1 | 1 | 1 | 1.2 |
| M-M6 | `hostile_outputs.rs:129, :153, :200, :230` (4 hostile outputs through one `Accept::new()`) | one claimed job per case | 4 -> 1 | 3 | 3 | 4.2 |
| M-M7 | `errors.rs:19, :33, :50, :65` (one `CASES` table asserted four ways; `:65` repeats `:50`) | pure, same table | 4 -> 1 | 3 | 0 | 0 |
| M-M8 | `media/config.rs:92+107` (lease 4 s / 2 h refused, 5 s / 1 h accepted), `:123+138` (attempts 0/11 refused, 1/10 accepted) | boundary pairs | 4 -> 2 | 2 | 0 | 0 |
| M-V1 | `20_vault_service/tests/vault/rls.rs:50, :63, :76` and `:94, :126` | two accounts, same fixture | 5 -> 2 | 3 | 3 | 2.4 |
| M-V2 | `service_header.rs:77+96` (create over cap / replace over cap), `:118+144` (stale ETag / malformed ETag) | one vault, same call differs by input | 4 -> 2 | 2 | 2 | 2.1 |
| M-V3 | `lifecycle.rs:123, :137` (erase twice / erase without a vault: both "nothing remaining") | same hook call | 2 -> 1 | 1 | 1 | 0.7 |
| M-V4 | `vault/config.rs:57, :99, :114` (zero / negative / non-size refused naming the key) | pure | 3 -> 1 | 2 | 0 | 0 |
| M-V5 | `service_root.rs:12, :50, :146` (foreign / unknown / tombstoned / file / account root all "NotFound and stores nothing") | one account fixture, several roots | 3 -> 1 | 2 | 2 | 2.2 |
| M-H1 | `11_http_api/tests/it/registry/diff.rs:49, :66, :86, :101, :119, :136, :155, :186, :202, :239` (`mutated(edit)` + `reasons()` + expected list) | helpers already shared | 10 -> 1 | 9 | 0 | 0 |
| M-H2 | `it/shutdown/downloads.rs` h1 and h2 variants (2.05 s each of real waiting) | same scenario over two protocols; run `join!`ed | 2 -> 1 | 1 | 0 | about 2 s wall |

If the owner keeps the server composition tests (R-S2), the same trick applies: `composition_root.rs` 13 -> 1 and `api_services.rs` 4 -> 1 (15 tests, 15 DB clones, about 14 s), because each builds the same `Root::new()`.

## Section 3. Tests that do not test our business logic (REMOVE candidates, owner approval)

| # | Tests | Reason | Tests | Seconds |
|---|---|---|---:|---:|
| R-I1 | `01_identity/tests/harness.rs` (all 9: two harnesses get different databases; each connects to its own; role is `sunnycloud`; fixture role; fixture timestamps follow the clock; manual clock starts at START; providers point at mock-idp; short durations; connections return to baseline) | They test the test harness and Postgres roles, not identity. Doc: AC-6 "the harness gives each test its own database..." | 9 | 11.9 |
| R-I2 | `migration.rs:86, :107` (up/down/up and down removes tables) | Postgres DDL and `sc_db` Migrator; AC-1 | 2 | 3.1 |
| R-I3 | `scopes.rs:90, :109` | Duplicates, see D1, D2 | 2 | 2.7 |
| R-I4 | `authenticator.rs:241` `credential_has_exactly_two_variants` | Asserts the shape of a Rust enum with a `match`; tests the language | 1 | 0.0 |
| R-I5 | `rls.rs:101, :130, :143` (`CREATE TABLE`, `ALTER TABLE`, `SET ROLE` as the API role are permission denied) | Postgres privilege behaviour of a role we create in a migration; the same three checks exist in `media/rls.rs:203, :234`, `vault/rls.rs:170`, `vault/schema.rs:221, :241` | 3 | 3.8 |
| R-I6 | `hot_path.rs:24` | PT-01-1 is waived in Round 4; 16 tasks over 100 principals | 1 | 2.4 |
| R-H1 | `11_http_api/tests/it/harness_scripting.rs:11, :37, :56` | Tests the scripted-port stub and the connection gauge of the test server | 3 | 0.0 |
| R-H2 | `it/matrices/coverage.rs:50, :101, :155, :208, :237` (+ the ignored `:270`, which needs a real stack and never runs) | Tests of the test generators and the matrix runner. Keep `:78` (the registry has a case for every operation), it guards our API | 5 (+1 ignored) | 0.2 |
| R-H3 | `it/registry/oas_validator.rs:149` `the_validator_rejects_each_kind_of_broken_document` | Tests a validator written for tests | 1 | 0.0 |
| R-H4 | `it/abuse.rs:66, :107, :147, :187`, `it/keepalive.rs:21, :52`, `it/h2_settings.rs:53, :71` | Assert hyper/h2 behaviour (flood, CONTINUATION, 17 KiB header list, PING keepalive, SETTINGS on the wire) from one config field each; the config mapping is already proved by `src/accept.rs` `every_connection_setting_is_taken_from_the_config` | 8 | 7.2 |
| R-H5 | `lifecycle.rs:96, :114`, `identity/registry.rs:298`, `it/middleware/client_ip.rs` x3 | Duplicates D3 to D6 | 6 | 0.1 |
| R-M1 | `08_media_jobs/tests/media/migration.rs` (6: up/down/up, ordering of migrations, columns of the data model, partial index definitions, `jobs_is_tuned_for_churn` reads `reloptions`, vocabulary check) | Postgres DDL shape and storage parameters | 6 | 6.1 |
| R-M2 | Waived PT-08-1/2: `media_perf/` (3), `plans.rs` (3, incl. `seeding_gives_100000_queued_jobs`, a test of the fixture), `queue_plan.rs` (2), `thumb_states.rs` `both_probes_are_index_lookups_with_100000_rows_per_table`, `system_scope_repo.rs` `the_claim_and_the_count_keep_their_indexes...` | EXPLAIN plans and throughput on 100,000 seeded rows: Postgres planner, hardware budget; Round 4 waived PT-08-1 and PT-08-2 | 10 | 38.4 |
| R-M3 | `media/rls.rs:203, :234` | Postgres privileges, as R-I5 | 2 | 2.4 |
| R-V1 | `vault/schema.rs:73, :97, :129, :221, :241` and duplicates `:163, :194` (D12) | DDL shape, `no_vault_files` table absent, RLS flag, grants, up/down/up | 7 | 6.7 |
| R-V2 | `vault/rls.rs:170` | Postgres privileges, as R-I5 | 1 | 0.8 |
| R-S1 | `server/tests/crate_graph.rs` (19; 17 use synthetic metadata to test the checker, 2 run `cargo tree`), `wasm_split.rs` (2), `source_hygiene.rs` (2: workspace lints, "no placeholder bodies"), `wiring_flows.rs` (7: grep of source text for production callers), `cli_suite/coverage_map.rs` + `one_operation.rs` (4: do the test names named in a table exist) | Shape of the crate graph and of source text; tests about tests. Dependency rules are already CI gates (cargo deny, clippy) | 34 | 2.6 |
| R-S2 | `composition_root.rs` (13) and `api_services.rs` (4) | Dependency-injection wiring: pointer equality of services, list order, "one instance". No business rule is decided here. Alternative: merge (section 2 note) | 17 | 15.8 |
| R-S3 | `scheduler_overhead.rs` (19.2 s) | PT-12-2 waived in Round 4; asserts at most 10 statements and 2 connections of idle janitors | 1 | 19.2 |
| R-S4 | `config_binary.rs` (10) | Duplicates D9 | 10 | 15.2 |
| R-S5 | `key_commands.rs:154`, `maintenance_commands.rs:127`, `binary.rs` (4) | Duplicates D7, D8 | 6 | 0.1 |

## Section 4. Other over-testing (kept, but the cost can drop)

| Test | Cost | Finding | Does the AC text demand it? |
|---|---|---|---|
| `01_identity/tests/account_creation_race.rs:72` | 8.5 s | 200 iterations of 2 and 16 racers, one DB each iteration | Yes: AZ-3685 AC-75 "200 iterations, 2 and 16 racers" (IT-01-8, NFT-SEC-48). Needs an owner waiver to cut to about 20 (saves about 7.6 s). |
| `token_storage.rs:136` | 3.6 s | 100 tokens per family | Yes: AZ-3692 AC-4 "100 tokens per kind". Waiver needed. |
| `vault/service_race.rs:11` | 1.1 s | 50 racers | Yes, AC-5 of AZ-3923 names 50. Keep. |
| `vault/service_unlock_failure.rs:38` | 1.0 s | 20 reports | Yes, AZ-3924 AC-1 names 20. Keep. |
| `media/accept_input.rs:120` | 9.5 s | 4 MB and 12 MiB plus 1,234 B plaintext through the real blob writer; block size is 2 MiB (`shared/ids_hashing/src/hashing.rs:7`), so 2 MiB + 1 byte already crosses a block | No: AZ-3842 AC-72 says "exact length" and names no size. Shrink the fixture, saves about 8 s. |
| `server/tests/key_commands.rs` `rewrap_loops_to_zero_with_progress...` | 4.8 s | Every scripted call sleeps 1,200 ms to beat the 500 ms interval, 4 calls | The AC names "each call taking longer than `cli_progress_interval` (500 ms in tests)"; a 100 ms interval and 150 ms calls prove the same and save about 4 s. Needs the interval to be a test input, which it already is. |
| `server/tests/scrub_commands.rs` progress line test | 2.4 s | same pattern | Same. |
| `it/limits/timers.rs:121` `long_polls_and_downloads_keep_their_own_clocks` | 6.0 s | Real wait of `wait + 5 s` for the silent long poll | The margin of 5 s is part of the contract (`silent >= 6 s`); a configurable margin would let the test use 1 s. |
| `it/ops.rs:130` | 2.0 s | A check that never answers; waits for the real 2 s check timeout | Timeout is configurable; shorten in test config. |
| `composition_scheduling.rs` janitors-at-200 ms test | 8.8 s | Real scheduler over 200 ms for all janitors | Wiring (UNSURE below). |

## Section 5. Unsure, not proposed

| Group | Tests | Seconds | Why unsure |
|---|---:|---:|---|
| `server/composition_scheduling.rs` | 6 | 13.3 | Readiness semantics (`/readyz` list, DB gone, migration pending) are our operational rules, but they mix wiring with a real database. |
| `server/migrate.rs`, `migrate_interrupted.rs` | 11 | 10.7 | Real binary against Postgres; looks like `sc_db` Migrator behaviour (infra), but they are the product's upgrade path (IT-12-10, IT-12-11). Owner call. |
| `server/serve_start.rs`, `serve_stop.rs`, `serve_logs.rs`, `serve_setup_token.rs` | 19 | 18.3 | Real `sunnycloud serve` process, SIGTERM, ordering of shutdown and restart-resume (NFT-RES-22). Integration layer; some rules are duplicated lower (D13). |
| `server/sigint.rs`, `rewrap_sigint.rs`, `scrub_sigint.rs`, `healthcheck_ops_addr.rs`, `test_clock_serve.rs`, `doctor_preflight.rs` | 14 | 3.1 | Process and signal behaviour; `doctor_preflight.rs` repeats `command_config.rs` and `doctor_command.rs` at binary level. |
| `server/lazy_context.rs` | 7 | 0.1 | A generic lazy service container; our code but infrastructure. |
| CLI per-command exit-mapping tests: `user_commands`, `maintenance_commands`, `identity_commands`, `media_commands`, `key_commands`, `dev_seed_commands`, `scrub_commands`, `doctor_command`, `exit_codes`, `command_tree`, `command_log`, `secret_once` | about 80 | about 1.5 (plus the two 2.4 s and 4.8 s timing tests of section 4) | `cli_suite/exit_rules.rs` already proves exit 0 / 2 / 3 and the one-envelope rule for every command; the per-command tests add the specific owner code and argument forwarding. Thin delivery layer. |
| `01_identity/tests/scopes.rs:52, :140` | 2 | 2.7 | `:52` repeats the unit matrix in `src/scope.rs:35` on principals from the DB; `:140` repeats `session_cache.rs:203` through the authenticator. |
| `01_identity/tests/geoip.rs` | 7 | 1.2 | Reads a MaxMind file with the real `maxminddb` crate (third party), but the private-address and missing-file rules are ours. |
| `01_identity/tests/doctor.rs` | 6 | 7.9 | Overlaps the six unit tests in `src/doctor.rs`; adds real provider clients. |
| `01_identity/tests/sign_in_begin.rs:195` | 1 | 1.1 | Boots a DB harness to check `IdentitySignIn::new` rejects http; the same rule is in `config.rs:118` and `config_public_url.rs:58`. |
| `11_http_api/tests/it/content/headers.rs:105, :134` | 2 | 0.0 | Look like `src/content/tests.rs` (long name cut, HEAD keeps headers) but also assert quote escaping and content-type. |
| `it/identity/device_login_e2e.rs`, `session_tokens_e2e.rs` | 3 | 0.5 | Cross-crate: sync-core's real client against the real routes (owner kept the sync-core real-stack cases in Round 4). |
| `it/registry/naming.rs`, `scopes.rs`, `declarations.rs`, `parity.rs`, `placement.rs` | about 25 | 0.5 | Document-shape checks of the generated OpenAPI. Several overlap (class of every operation is asserted in `scopes.rs:137`, `identity/registry.rs:272`, `auth/classes.rs:11`), but I did not read all rows. |
| `vault/schema.rs:144` | 1 | 0.9 | Composite foreign key keeps a vault to its own account's root; the service refuses first (`service_root.rs:50`), the key is the backstop. |
| `media/effect_plan.rs:216, :241, :259` | 3 | 3.9 | Count statements per entry; guards against N+1, borderline. |

## Totals

| | Tests | Est. seconds (summed, inflated) |
|---|---:|---:|
| Proposed removal, needs owner approval (R-I1..R-S5) | 136 (18 identity, 24 http-api incl. 1 ignored, 18 media, 8 vault, 68 server) | 138.7 |
| Proposed merge, allowed without approval (M-*) | 90 tests saved (47 identity, 23 media, 10 vault, 10 http-api) | about 68 (identity 38.6, media 21.6, vault 7.4) |
| Together | 226 of 4,578 (4.9 %) | about 207 |
| Unsure, not counted | about 187 | about 66 |
| Section 4 (needs shrinking or a waiver, not counted) | 0 tests | up to about 28 |

Removals by kind (each test counted once): waived-perf leftovers 12 tests / about 60 s (hot_path 1, media_perf 3, plans 3, queue_plan 2, thumb_states 1, system_scope_repo 1, scheduler_overhead 1); infrastructure and wiring (Postgres DDL, privileges, hyper, DI wiring, real-binary config) 65 tests / about 73 s; duplicates 14 tests / about 3 s; tests of tests, harness self-tests and source or crate shape 45 tests / about 3 s.

Waiver wording to add under Round 4 for the removed ids (suggested): "AC-6 test harness (identity), AC-1 migrations (identity, media, vault), Postgres privileges (AC-3 of identity, media, vault), hyper/h2 flood and keepalive limits (E-21/c03), crate graph and source shape (AZ-3789 AC-6, wasm split), composition wiring (AZ-3789), real-binary configuration refusals (AZ-3790): behaviour of Postgres, hyper or our own build, not product logic; the library-level tests named in D1..D14 keep each rule covered."
