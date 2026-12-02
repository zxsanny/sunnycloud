# Review: client, shared and decoder test suites (read-only)

Scope: everything under `src/` except `src/components/*`, `src/server`, `src/web`. Nothing was built, run or edited. Times are from `run2_times.txt` (measured under load, inflated; use for ranking only). Every removal below needs owner approval and a waiver line in `_docs/02_document/tests/gap-decisions.md` "Round 4" format; merges keep every assertion and need no approval.

In scope: **1917 tests, 637.8 s** (of 4,578 in the workspace).

## Per-crate table

| Crate | Tests | Seconds (sum) | Verdict |
|---|---:|---:|---|
| sync-core | 257 | 72.2 | Protocol/client logic stays. Remove the 23 tests of the fake-server fixture, 1 fake-auth test, 15 crate-graph/source-text tests. Merge hash_resume 7->3. |
| decoder-runner | 253 | 350.4 | Real-ffmpeg media pipeline (owner keeps media tests). Small duplicates only (3 remove, 3->1 merge). Two unit-level/runner-level stall and wall kill pairs are in "unsure". |
| sunnycloud-worker | 226 | 38.5 | Slot-loop and API logic stay. Remove crate-graph/binary-symbol/source-scan files (11) and 4 re-tests of shared config ranges. |
| sunnycloud-daemon | 181 | 7.3 | Sync/updater/auth/delete-guard logic stays. 4 remove (3 real-socket twins, 1 kernel probe); filesystem wrapper tests are in "unsure". |
| media-shared | 137 | 7.4 | Protocol/policy logic stays. Remove 8 crate-graph tests and 5 covered by the exhaustive strictness test; merge 5->1. |
| contracts | 93 | 1.2 | Almost all remove: the tests define their own recording doubles for server trait ports and test the doubles (85 of 93). Keep the 8 secret-redaction tests. |
| mobile_backup | 92 | 12.8 | Backup logic stays. Remove 3 crate-graph tests; merges camera_folder 4->1 and two_processes 2->1. SQLite durability tests in "unsure". |
| sc_config | 80 | 5.5 | Config rules stay. 7 removals covered by the table-wide sweep, 1 timing test. Random-load property test is costly (4.4 s). |
| sync-core-proto | 77 | 18.3 | Logic stays. Remove 4 dependency-tree tests and 1 timing test; merges page_check 9->1, server_url 2->1. |
| sc_names | 59 | 8.9 | Keep name rules; remove 6 (unicode table digest, version constants, vacuous debug perf test, corpus size test, 2 purity source scans). |
| sc_db | 54 | 57.7 | Real-Postgres tests of our DB layer. Keep; 2->1 merge of the unreachable-database cases. |
| sunnycloud-fake-decoder | 52 | 1.3 | All tests are of a test double ("FD is a fault and protocol stub only"). Remove with owner approval. |
| sc_observability | 49 | 1.4 | Keep logging/metrics logic; remove 2 crate-graph tests and 2 timing-budget tests. |
| sunnycloud-settings-testkit | 46 | 13.0 | All 46 tests are of test tooling (stub daemon, UI driver, script parser). Remove with owner approval. |
| ipc_schema | 41 | 1.2 | Wire logic stays. Remove 10 source-text/constant tests; merge pair_spec 4->1. |
| sc_error | 34 | 3.0 | Remove the 6 silent-catch source scanner tests. |
| sunnycloud-settings | 34 | 3.8 | Client logic stays. No removal. |
| sc_audit | 29 | 21.5 | Real-Postgres audit writer/privilege/retention tests: our migrations and writer. Keep. |
| sc_ratelimit | 28 | 0.3 | Keep; merge ac7 4->1. |
| sc_clock | 27 | 0.5 | Keep; 2 allocation-count tests in "unsure" (sc_clock/sc_error no_alloc). |
| sc_ids | 26 | 1.9 | Keep; remove 1 test of the OS random generator (million tokens). |
| vault-core | 23 | 6.1 | Crypto logic stays. Remove 9 crate-graph, 4 source-scan, 8 doc/contract-text tests. |
| sync-core-wasm | 14 | 2.1 | Keep the vector gate and adapter test; remove 3 tests of the vector file itself. |
| sc_testdb | 5 | 1.5 | All 5 tests are of the test-database helper. Remove with owner approval. |

Per binary (`crate::binary`; a bare crate name is the in-source `#[cfg(test)]` modules):

| crate::binary | Tests | Seconds |
|---|---:|---:|
| contracts::admin_quota | 4 | 0.04 |
| contracts::blob_errors | 4 | 0.03 |
| contracts::blob_types | 4 | 0.04 |
| contracts::blobstore | 8 | 0.09 |
| contracts::commit_effect | 6 | 0.07 |
| contracts::errors | 6 | 0.06 |
| contracts::feed | 6 | 0.07 |
| contracts::identity | 7 | 0.09 |
| contracts::listing | 6 | 0.18 |
| contracts::media | 8 | 0.10 |
| contracts::registries | 5 | 0.07 |
| contracts::sharing | 7 | 0.08 |
| contracts::token_debug | 5 | 0.05 |
| contracts::transfer | 6 | 0.07 |
| contracts::tree | 5 | 0.07 |
| contracts::tx_join | 2 | 0.02 |
| contracts::vault | 4 | 0.04 |
| decoder-runner | 143 | 38.49 |
| decoder-runner::container | 6 | 0.05 |
| decoder-runner::containment | 8 | 6.56 |
| decoder-runner::image_bounds | 3 | 2.17 |
| decoder-runner::image_fidelity | 2 | 32.72 |
| decoder-runner::image_hostile | 4 | 4.78 |
| decoder-runner::image_render | 13 | 22.22 |
| decoder-runner::nvenc_probe | 2 | 6.26 |
| decoder-runner::poster_proofs | 3 | 5.27 |
| decoder-runner::probe_bounds | 2 | 8.69 |
| decoder-runner::probe_facts | 3 | 6.47 |
| decoder-runner::release_check | 2 | 0.65 |
| decoder-runner::runner_process | 11 | 1.12 |
| decoder-runner::safe_open | 3 | 0.20 |
| decoder-runner::socket_loop | 13 | 3.91 |
| decoder-runner::video_jobs | 10 | 15.48 |
| decoder-runner::video_kills | 8 | 51.23 |
| decoder-runner::video_transcode | 16 | 114.06 |
| decoder-runner::watchdog | 1 | 30.05 |
| ipc_schema::dispatch | 3 | 0.21 |
| ipc_schema::framing | 12 | 0.44 |
| ipc_schema::schema_walk | 8 | 0.19 |
| ipc_schema::wire | 18 | 0.41 |
| media-shared | 2 | 0.01 |
| media-shared::crate_graph | 8 | 6.58 |
| media-shared::decoder_strict | 12 | 0.07 |
| media-shared::frame_alloc | 1 | 0.01 |
| media-shared::frame_codec | 19 | 0.11 |
| media-shared::fuzz_parser | 4 | 0.08 |
| media-shared::job_tables | 14 | 0.08 |
| media-shared::plan_schema | 5 | 0.03 |
| media-shared::policy_cpu_plan | 2 | 0.01 |
| media-shared::policy_rules | 19 | 0.10 |
| media-shared::protocol_ranges | 13 | 0.09 |
| media-shared::protocol_strict | 13 | 0.08 |
| media-shared::roundtrip | 5 | 0.03 |
| media-shared::session_rules | 8 | 0.05 |
| media-shared::wire_names | 12 | 0.07 |
| mobile_backup | 21 | 2.42 |
| mobile_backup::crate_graph | 3 | 1.04 |
| mobile_backup::run_backup | 62 | 9.24 |
| mobile_backup::set_server | 6 | 0.10 |
| sc_audit | 7 | 0.05 |
| sc_audit::export | 3 | 3.14 |
| sc_audit::privileges | 6 | 5.24 |
| sc_audit::retention | 3 | 3.02 |
| sc_audit::writer | 10 | 10.09 |
| sc_clock::manual_clock | 7 | 0.05 |
| sc_clock::no_alloc | 1 | 0.01 |
| sc_clock::offset_clock | 6 | 0.34 |
| sc_clock::shutdown | 4 | 0.04 |
| sc_clock::timestamp | 4 | 0.02 |
| sc_clock::wake_gap | 5 | 0.03 |
| sc_config | 6 | 0.03 |
| sc_config::keys | 6 | 0.04 |
| sc_config::ranges | 9 | 0.08 |
| sc_config::release_and_reload | 6 | 0.07 |
| sc_config::removed_keys | 3 | 0.02 |
| sc_config::robustness | 3 | 4.76 |
| sc_config::rules | 23 | 0.18 |
| sc_config::secrets | 12 | 0.10 |
| sc_config::table | 12 | 0.23 |
| sc_db | 54 | 57.70 |
| sc_error::client_parse | 11 | 0.17 |
| sc_error::code_table | 4 | 0.04 |
| sc_error::correlation_id | 5 | 0.04 |
| sc_error::no_alloc | 1 | 0.01 |
| sc_error::problem_body | 7 | 0.06 |
| sc_error::silent_catch | 6 | 2.66 |
| sc_ids::hashing | 8 | 0.07 |
| sc_ids::ids | 2 | 0.02 |
| sc_ids::tokens | 13 | 1.70 |
| sc_ids::vectors | 3 | 0.14 |
| sc_names | 1 | 0.01 |
| sc_names::accept_reject | 7 | 0.07 |
| sc_names::conflict | 12 | 0.16 |
| sc_names::corpus | 3 | 0.03 |
| sc_names::escape | 11 | 0.10 |
| sc_names::key | 10 | 4.33 |
| sc_names::path_portable | 6 | 0.07 |
| sc_names::perf | 1 | 0.01 |
| sc_names::properties | 6 | 4.07 |
| sc_names::purity | 2 | 0.02 |
| sc_observability | 8 | 0.08 |
| sc_observability::crate_graph | 2 | 0.58 |
| sc_observability::db_collector | 2 | 0.24 |
| sc_observability::logging_global | 1 | 0.01 |
| sc_observability::logging_redaction | 4 | 0.04 |
| sc_observability::logging_schema | 14 | 0.15 |
| sc_observability::metrics | 11 | 0.18 |
| sc_observability::ops_router | 7 | 0.17 |
| sc_ratelimit | 4 | 0.04 |
| sc_ratelimit::behaviour | 15 | 0.18 |
| sc_ratelimit::limits | 9 | 0.09 |
| sc_testdb::test_db | 5 | 1.51 |
| sunnycloud-daemon | 150 | 4.63 |
| sunnycloud-daemon::platform_fs_inspect | 6 | 0.05 |
| sunnycloud-daemon::platform_fs_names | 7 | 0.05 |
| sunnycloud-daemon::platform_fs_replace | 1 | 0.04 |
| sunnycloud-daemon::platform_fs_swapper | 1 | 0.10 |
| sunnycloud-daemon::platform_fs_trash | 6 | 0.05 |
| sunnycloud-daemon::token_keyring | 6 | 2.27 |
| sunnycloud-daemon::update_sign | 4 | 0.06 |
| sunnycloud-fake-decoder | 17 | 0.19 |
| sunnycloud-fake-decoder::record | 9 | 0.22 |
| sunnycloud-fake-decoder::replay | 10 | 0.73 |
| sunnycloud-fake-decoder::script | 16 | 0.13 |
| sunnycloud-settings | 13 | 0.09 |
| sunnycloud-settings-testkit | 12 | 0.60 |
| sunnycloud-settings-testkit::not_shipped | 2 | 0.01 |
| sunnycloud-settings-testkit::script_parse | 4 | 0.03 |
| sunnycloud-settings-testkit::stub_defaults | 13 | 0.12 |
| sunnycloud-settings-testkit::stub_scripted | 15 | 12.23 |
| sunnycloud-settings::calls | 6 | 0.55 |
| sunnycloud-settings::hostile | 5 | 1.51 |
| sunnycloud-settings::reconnect | 1 | 0.48 |
| sunnycloud-settings::timeout | 2 | 0.69 |
| sunnycloud-settings::trust_unix | 7 | 0.49 |
| sunnycloud-worker | 52 | 0.81 |
| sunnycloud-worker::api_credentials | 7 | 0.08 |
| sunnycloud-worker::api_input | 8 | 0.30 |
| sunnycloud-worker::api_output | 4 | 0.12 |
| sunnycloud-worker::api_status | 11 | 0.12 |
| sunnycloud-worker::binary | 8 | 0.35 |
| sunnycloud-worker::clock_poll_release | 2 | 7.84 |
| sunnycloud-worker::config | 12 | 0.10 |
| sunnycloud-worker::crate_graph | 5 | 15.84 |
| sunnycloud-worker::decoder_calls | 7 | 0.44 |
| sunnycloud-worker::decoder_gate | 9 | 2.84 |
| sunnycloud-worker::decoder_hostile | 7 | 0.24 |
| sunnycloud-worker::decoder_idle | 4 | 0.03 |
| sunnycloud-worker::decoder_memory | 1 | 0.03 |
| sunnycloud-worker::ops | 5 | 0.04 |
| sunnycloud-worker::scratch | 14 | 0.10 |
| sunnycloud-worker::slot_loop_config | 5 | 0.04 |
| sunnycloud-worker::slot_loop_flow | 9 | 0.10 |
| sunnycloud-worker::slot_loop_lanes | 1 | 0.84 |
| sunnycloud-worker::slot_loop_lease | 3 | 1.54 |
| sunnycloud-worker::slot_loop_logs | 1 | 0.12 |
| sunnycloud-worker::slot_loop_nvenc | 2 | 0.04 |
| sunnycloud-worker::slot_loop_reactions | 9 | 0.09 |
| sunnycloud-worker::slot_loop_reconnect | 1 | 0.23 |
| sunnycloud-worker::slot_loop_retry | 16 | 0.19 |
| sunnycloud-worker::slot_loop_shutdown | 4 | 0.66 |
| sunnycloud-worker::slot_loop_watchdog | 6 | 2.34 |
| sunnycloud-worker::supervisor | 6 | 2.93 |
| sunnycloud-worker::wiring | 4 | 0.03 |
| sunnycloud-worker::worker_metrics | 3 | 0.04 |
| sync-core | 25 | 0.16 |
| sync-core-proto::dependency_tree | 4 | 3.44 |
| sync-core-proto::dto | 20 | 0.23 |
| sync-core-proto::hashing | 4 | 0.21 |
| sync-core-proto::keys | 4 | 0.04 |
| sync-core-proto::page_check | 10 | 0.09 |
| sync-core-proto::planner_cost | 1 | 0.02 |
| sync-core-proto::planner_property | 1 | 13.92 |
| sync-core-proto::planner_reactions | 28 | 0.27 |
| sync-core-proto::server_url | 5 | 0.06 |
| sync-core-wasm | 9 | 0.08 |
| sync-core-wasm::vectors | 5 | 2.03 |
| sync-core::connect_h2_settings | 1 | 0.38 |
| sync-core::connect_negotiation | 10 | 1.43 |
| sync-core::connect_transport | 12 | 0.49 |
| sync-core::credential_unavailable | 3 | 0.17 |
| sync-core::download_resume | 3 | 2.84 |
| sync-core::download_verified | 14 | 2.38 |
| sync-core::feed_pages | 5 | 0.57 |
| sync-core::feed_resync | 2 | 0.12 |
| sync-core::feed_timing | 2 | 5.02 |
| sync-core::fixture_answers | 5 | 1.37 |
| sync-core::fixture_faults | 8 | 5.67 |
| sync-core::fixture_isolation | 3 | 0.55 |
| sync-core::fixture_redirect | 2 | 0.16 |
| sync-core::fixture_transport | 5 | 0.09 |
| sync-core::hash_guards | 7 | 1.55 |
| sync-core::hash_results | 4 | 1.00 |
| sync-core::hash_resume | 7 | 27.71 |
| sync-core::host_traits | 3 | 1.07 |
| sync-core::malicious_server | 1 | 0.36 |
| sync-core::release_isolation | 7 | 1.89 |
| sync-core::request_cancel | 3 | 0.18 |
| sync-core::request_retry | 6 | 0.93 |
| sync-core::request_secrets | 3 | 0.32 |
| sync-core::small_stage_one | 4 | 0.22 |
| sync-core::small_upload_batch | 8 | 1.15 |
| sync-core::small_upload_pacing | 3 | 0.75 |
| sync-core::small_upload_results | 9 | 0.52 |
| sync-core::sync_config | 7 | 0.04 |
| sync-core::token_grants | 10 | 0.56 |
| sync-core::token_refresh | 8 | 1.06 |
| sync-core::token_secrets | 1 | 0.42 |
| sync-core::token_wire | 3 | 0.16 |
| sync-core::tree_listing | 5 | 0.36 |
| sync-core::tree_lookup | 10 | 1.01 |
| sync-core::tree_mutations | 8 | 0.73 |
| sync-core::uniffi_isolation | 6 | 3.72 |
| sync-core::upload_blocks | 4 | 2.01 |
| sync-core::upload_commit | 7 | 1.64 |
| sync-core::upload_keys | 3 | 0.78 |
| sync-core::wire_table | 18 | 0.18 |
| sync-core::wire_table_property | 2 | 0.46 |
| vault-core | 10 | 0.11 |
| vault-core::crate_graph | 9 | 6.00 |
| vault-core::randomness | 4 | 0.04 |

All paths below are relative to `src/`. "Seconds" are the under-load figures of `run2_times.txt`.

## 1. Duplicate coverage (removal candidates, owner approval needed)

For each: test proposed for removal, the test that already proves it, the acceptance-criteria ids in the doc comments, and what would be left unproved.

| # | Remove (file:line, name, s) | Already proved by | AC ids | Left unproved if removed |
|---|---|---|---|---|
| D1a | `shared/config/tests/rules.rs:14` `ac1_retention_over_ceiling_refuses_start_in_production` (0.007) | `shared/config/tests/table.rs:241` `ceilings_bind_in_every_environment_and_duration_floors_only_in_production`: loops over EVERY key of `TABLE` with a range (incl. `retention`, 0s..90d), every reader, "above" value in production, test and development, same `OutOfRange{min,max}` problem | AC-1 (config) | nothing |
| D1b | `rules.rs:57` `az4431_the_ceiling_binds_in_every_environment_with_the_same_error` (0.008) | same sweep (`table.rs:241`), which already runs "above ceiling in all three environments" | AZ-4431 | nothing |
| D1c | `rules.rs:87` `az4431_the_duration_floor_binds_only_in_production` (0.008) | same sweep: "below floor": production gives `ForbiddenInRelease`, test/development load fine (`is_duration` branch, table.rs:262-297) | AZ-4431 | nothing (it uses `job_lease` 1s; the sweep covers it) |
| D1d | `rules.rs:268` `job_attempts_range_binds_in_every_environment` (0.007) | same sweep (a non-duration key: above in all environments) | AC (job attempts) | nothing |
| D1e | `shared/config/tests/ranges.rs:58` `a_timer_of_ten_billion_billion_seconds_refuses_the_start_naming_the_key` (0.007) | `ranges.rs:84` `az4431_an_absurd_timer_is_refused_by_the_same_error_in_every_environment`: same keys, same readers, same value, same expected problem, over three environments instead of production only | AZ-4424, AZ-4431 | nothing (strict subset) |
| D1f | `ranges.rs:211` `az4439_a_zero_decoder_limit_is_refused_naming_the_key_in_every_environment` (0.013) | the sweep: for the six limit keys (min `1`/`1B`) the "below" value is `0`, expected `OutOfRange` in all environments (`table.rs:233-297`) | AZ-4439 | nothing |
| D1g | `ranges.rs:39` `each_timer_key_has_its_documented_range_in_the_table` (0.007) | `ranges.rs:84` already asserts `Reason::OutOfRange{min,max}` equal to the same literals, and the range comes from `TABLE`; this test compares the table to a copy of itself | AZ-4424 | nothing |
| D2 (4) | `worker/tests/config.rs:198` `az4424_an_absurd_timer_refuses_the_start...` (0.009), `:219` `az4424_a_timer_at_its_ceiling_loads_and_one_millisecond_above_is_refused` (0.012), `:247` `az4431_the_refusal_is_the_shared_config_error...` (0.009), `:277` `az4439_a_zero_limit_refuses_the_worker_start...` (0.012) | `shared/config/tests/ranges.rs:58-211` and `table.rs:241`: they iterate `readers_of(key)`, which includes `Reader::Worker`; the worker test only re-runs the shared rule through `load_settings` | AZ-4424, AZ-4431, AZ-4439 | Only what the worker adds on top: `WorkerError::exit_code() == 3` for a range error and the `Display` text. Exit code 3 for other config errors stays proved by `config.rs` `ac1_an_invalid_duration_and_a_missing_token_are_both_listed` and `binary.rs` `ac1_the_worker_refuses_to_start_naming_every_problem`. Owner may prefer to keep one of the four. |
| D3a | `media-shared/tests/decoder_strict.rs:108` `a_reply_with_one_extra_field_fails_to_parse`, `:117` `an_extra_field_inside_a_nested_probe_fails_to_parse`, `:129` `an_extra_field_in_a_request_limits_fails_to_parse` (0.006 each) | `decoder_strict.rs:75` `every_response_rejects_an_extra_field` and `every_request_rejects_an_extra_field`: `assert_strict` adds one extra field to EVERY object, nested ones too (`mutants`, :14-40); the samples in `common/mod.rs` hold `ImageResult`, `TranscodeResult{probe_of_output}` and `RenderStill{limits}` | AC-2 (media-shared) | nothing |
| D3b | `media-shared/tests/roundtrip.rs:89` `decoder_protocol_module_round_trips` (0.007) and `:62` `policy_module_round_trips` (0.006) | `decoder_strict.rs` `assert_strict` first asserts `from_value(to_value(x)) == x` for every request, response, event, decode error, plan, decision, probe, capabilities and limits sample; `frame_codec.rs:75` `every_message_round_trips_through_a_frame` round-trips every message | AC-1 (names "every type of the three modules round trips") | A few small values only: `LIMIT_KINDS`, `MediaKind`, `AudioStream`, `Params`, `OutputSpec`, `ImageResult{u32::MAX}`. The AC text names the round trip, so the owner may want a waiver or to keep these two. |
| D4a | `decoder/tests/image_render.rs:193` `a_decompression_bomb_header_of_900_megapixels_is_refused_at_once_with_the_default_limit` (0.44) | `decoder/tests/image_bounds.rs:75` `a_900_megapixel_header_is_refused_in_under_two_seconds_below_200_mib`: same input (`png_header_only(30_000, 30_000)`), same `LimitExceeded{Pixels}` answer, plus time and memory bounds | AZ-3857 AC-2 | nothing |
| D4b | `decoder/tests/video_jobs.rs:89` `an_hlg_clip_reports_its_transfer_characteristic` (0.92) and `:76` `a_rotated_clip_reports_its_display_matrix_angle_and_a_quicktime_file_is_probed` (0.97) | `decoder/tests/probe_facts.rs:158` `every_field_of_a_video_probe_equals_an_independent_ffprobe_of_the_same_file`: the HLG, rotated and QuickTime clips are cases, every field (transfer, matrix, rotation, codec, container, duration, `moov_first`) compared with an independent ffprobe | AZ-3858 | Literal expectations `arib-std-b67`, `Some(90)`, `hevc`, `mov` (the case test compares to ffprobe, not to a constant) |
| D5 | `desktop/daemon/src/ipc/tests/unix_endpoint.rs:91` `full_session_over_the_real_socket_records_no_token` (0.014), `:103` `malformed_input_over_the_real_socket_leaves_other_connections_working` (0.18), `:116` `two_subscribers_on_the_real_socket_receive_both_events` (0.01) | `desktop/daemon/src/ipc/tests/connection.rs:20,28,42`: the same three `scenarios::*` functions (token never on the wire, malformed input, two subscribers) run over an in-memory duplex | AC-48 (token) and the daemon IPC ACs | Only "the same thing over a real Unix socket" (OS socket layer). The endpoint permission tests in `unix_endpoint.rs` stay. |

Subtotal D: 22 tests, about 2.7 s (D1 7, D2 4, D3 5, D4 3, D5 3; no overlap with section 3).

Same behaviour in two copies of the code (informational, no removal proposed): `desktop/daemon/src/ipc/tests/lines.rs` (5 tests) and `desktop/settings/src/daemon_client/frames.rs` tests (5) test two separate copies of one capped-line reader (`CappedLines` and `FrameReader`, each 51 and 126 lines). Removing a test would leave a copy untested; the real duplicate is the code. Also the plain-HTTP refusal is tested at three layers (`sync-core-proto/tests/server_url.rs`, `sync-core/tests/connect_negotiation.rs:27`, `mobile_backup/tests/set_server.rs:34`); each adds its own error mapping, so they are in "unsure".

## 2. Table-driven merges (allowed without approval; every assertion kept)

| # | Group | File:line | Tests -> 1 table | Est. seconds saved |
|---|---|---|---|---|
| M1 | `every_request/response/event/decode_error_rejects_an_extra_field`, `shared_policy_types_on_the_socket_reject_an_extra_field`: same Act (`assert_strict(sample)`), only the sample list differs | `media-shared/tests/decoder_strict.rs:67-100` | 5 -> 1 | 0.02 |
| M2 | `ac6_frame_of_65537_bytes`, `ac6_unknown_field`, `ac6_four_gib_length_prefix`: each is `assert_violation_ends_the_runner(closure)`; a table of three closures, one runner start each stays | `decoder/tests/runner_process.rs:207-227` | 3 -> 1 | 0.1 |
| M3 | four `a_deleted_folder_is_recreated_and_...` tests are one line each: `assert_folder_recreated_and_asset_retried_once(size, not_found, attempts)` with 4 argument rows | `mobile_backup/tests/run_backup/camera_folder.rs:81-100` | 4 -> 1 | 0.2 |
| M4 | `two_processes_over_100_assets...` and `..._300_assets_of_1_kib_to_1_mib...`: same Arrange/Act/Assert, only count and size formula differ. AC-78 says "exactly one server file is created"; it names no count. Merge as one 100-asset case with the mixed 1 KiB-1 MiB sizes (the 300-asset run is 5.96 s of the 6.1 s) | `mobile_backup/tests/run_backup/two_processes.rs:56-90` | 2 -> 1 | 5.9 (only if the count drops to 100; else 0) |
| M5 | `hash_resume.rs`: (a) `the_state_is_handed_to_the_host_after_blocks_32_64_and_96_of_100`, `a_resumed_run_hands_over_at_multiples_of_32_of_the_whole_file`, `a_store_that_fails_does_not_fail_the_hash` = "hash 100 blocks with a spy store", rows (no resume / resume at 40 / failing store); the resumed row can reuse the full hash of row 1 instead of hashing 200 MiB again. (b) `resume_after_64_blocks_reads_only_blocks_64_to_99...` and `a_run_stopped_after_64_blocks_resumes_from_the_state_it_handed_to_the_host` = one full hash, one failing run, one resume. (c) `a_state_with_more_blocks_than_the_file_has_is_a_changed_source` and `a_state_that_does_not_describe_its_own_blocks_is_refused_before_any_read` = refusals before any read | `sync-core/tests/hash_resume.rs:98-243` | 7 -> 3 | about 5 (27.7 s in total for the file; hashing 200 MiB per test is the cost) |
| M6 | `empty_page_with_the_same_cursor_passes`, `many_items_sharing_one_seq_ordered_by_node_id_pass`, `valid_page_passes_unchanged`, `v1_...` to `v6_...`: all `check_page(cursor, &page)` against an expected `Ok` or `PageRule` | `sync-core-proto/tests/page_check.rs:56-125` | 9 -> 1 | 0.07 |
| M7 | `ac7_a_zero_capacity...`, `ac7_a_zero_window...`, `ac7_a_zero_bucket_cap...`, `ac7_the_two_unset_limits...`: build a limiter from a table and expect a `ConfigError` | `shared/ratelimit/tests/behaviour.rs:172-214` | 4 -> 1 | 0.03 |
| M8 | `ac3_pair_spec_with_both/neither/one_target...` and `..._without_a_target_member`: decode a pair spec, expect invalid params or ok | `desktop/ipc_schema/tests/wire.rs:140-175` | 4 -> 1 | 0.05 |
| M9 | `unreachable_database_is_unavailable` (via `Db::connect`) and `an_unreachable_database_is_unavailable` (via `Db::inspect`): same arrange (config to `127.0.0.1:1`, 1 s timeout), two acts, same expected `DbError::Unavailable`; run both with `join!` | `shared/db/src/tests/roles.rs:114`, `inspect.rs:106` | 2 -> 1 | 2.0 |
| M10 | `text_without_a_host_or_with_another_scheme_is_invalid` and `user_info_query_fragment_bad_port_and_whitespace_are_invalid`: both loop `ServerUrl::parse(text, true) == Err(Invalid)` | `sync-core-proto/tests/server_url.rs:46-86` | 2 -> 1 | 0.01 |

Subtotal merges: 42 tests -> 12, **30 tests saved**, about **13 s** saved (5.9 of it only if M4 drops to 100 assets).

## 3. Tests that do not test our business logic (removal candidates, owner approval needed)

| Group | Tests, secs | Files and lines | Reason |
|---|---|---|---|
| A1 `contracts` | 85, 1.1 | `contracts/tests/*.rs` (all but token_debug.rs, `blob_types.rs:67`, `blob_errors.rs:29`, `sharing.rs:286`) | `contracts` holds trait and DTO declarations only. Each test file declares its own `struct Double` that implements the trait (for example `contracts/tests/vault.rs:14-60`) and then calls it: it tests the double. The rest are exact-variant-set checks (`blob_errors.rs:70`, `commit_effect.rs:159,189`, `errors.rs:149-326`), "object safe, Send, Sync" (`admin_quota.rs:298`, `identity/main.rs:252`, `feed.rs:221,232`), derive output (`commit_effect.rs:201` Display of an error, `blob_types.rs:83` `end - start + 1` on a literal, `blob_types.rs:90` constructs two enum values and matches them) and source scans (`listing.rs`: no HTTP type, dependency list, "no unimplemented body"; `tx_join.rs:153,235`; `blob_types.rs:51`). Kept: the 8 tests that print a DTO and check no token or key shows (`token_debug.rs` x5, `blob_types.rs:67`, `blob_errors.rs:29`, `sharing.rs:286`). AC-1..AC-6 of the contracts task. |
| A2a crate graph, binary symbols, source text | 76, 51.0 | `media-shared/tests/crate_graph.rs` (8, `cargo metadata` and `cargo tree`), `mobile_backup/tests/crate_graph.rs` (3), `shared/observability/tests/crate_graph.rs` (2, one is Send/Sync/object-safety of two traits), `worker/tests/crate_graph.rs` (5; builds the worker binary and greps symbols, 15.8 s), `worker/tests/wiring.rs` (4; greps source text, e.g. `ac2_no_test_double_is_named_in_non_test_sources`), `worker/tests/clock_poll_release.rs` (2; builds the release binary, 7.8 s), `vault-core/tests/crate_graph.rs` (9, 6.0 s), `vault-core/tests/randomness.rs` (4; manifest and source greps), `sync-core-proto/tests/dependency_tree.rs` (4, 3.4 s), `sync-core/tests/uniffi_isolation.rs` (6, `cargo tree` and Cargo.lock text), `sync-core/tests/release_isolation.rs` (7; the last one, `:181`, asserts that `lib.rs` contains the text `compile_error!`), `sync-core/tests/host_traits.rs:86,128` (2; scan every `.rs` file for `trait X` declarations), `desktop/ipc_schema/tests/schema_walk.rs` (8; `include_str!` of source files, ST-14-2 static half), `ipc_schema/tests/wire.rs:43,50` (constant table equals a literal list; `include_str!("../src/control.rs")` and parse `fn` lines), `shared/error/tests/silent_catch.rs` (6; regex scanner over all workspace source, 2.7 s), `shared/names/tests/purity.rs` (2; dependency list and source grep), `desktop/settings/test-tools/tests/not_shipped.rs` (2; manifest text) | Shape of the crate graph or of source text, not behaviour. `deny.toml` bans nothing, so these are the only guard of the layering; the owner decides whether layering counts as business logic. The release-binary checks are already a CI gate (`check-release-symbols.sh`, per gap-decisions Round 4: "stays as a gate and is itself the check for no test clock in release binaries"); `clippy`/`cargo deny` stay as gates. ACs: media-shared AC-4 (ADR-009), mobile_backup AC-1, observability AC-9, worker AC-5 (crate part) and AZ-3875, vault-core AC-1/3/5, sync-core-proto AC-1, AZ-3967 AC-1, AZ-3968 AC-1/5, AZ-3970 NFR and AZ-3959 AC-7, AC-48 (static half), the silent-catch gate of sc_error. The 8-thread `MemoryCheckpointStore` test (`host_traits.rs:183`) is kept. |
| A2b vault-core doc and contract text | 8, 0.1 | `vault-core/src/tests.rs:84,150,203,237,264,400,417,437` | Compare constants and the error set with the text of `_docs` contract files; one tests the parser of that text (`:264`), one tests a seeded drift of the check (`:417`), one a trait object (`:203`). Kept: `:98` no variant carries a secret-typed field and `:123` display names only non-secret fields. |
| A3a test fixture | 24, 7.9 | `sync-core/tests/fixture_answers.rs` (5), `fixture_faults.rs` (8), `fixture_isolation.rs` (3), `fixture_redirect.rs` (2), `fixture_transport.rs` (5), `token_wire.rs:68` | "AC-1..AC-5 of AZ-3970": scripted answers, fault injection, redirect catcher, TLS modes and 50-fixture start-up of the fake server in `tests/support`; the clients are `support::Client`, not the product. Only `fixture_answers.rs:158` also calls `map_problem`, and that mapping is proved by `wire_table.rs:25` `every_sc_error_code_has_a_documented_outcome`. `token_wire.rs:68` checks that `FakeAuth::mint_tokens` has the server's three keys. |
| A3b fake decoder | 52, 1.3 | `worker/fake-decoder/tests/record.rs` (9), `replay.rs` (10), `script.rs` (16), `src/{input,output,socket}.rs` unit tests (17) | `src/lib.rs:7`: "FD is a fault and protocol stub only. It never decodes anything". Tests of a test double (planting FIFOs, sparse files, hard links, replay scripts). The worker tests that use it stay. |
| A3c settings stub daemon and UI driver | 44, 13.0 | `desktop/settings/test-tools/tests/stub_scripted.rs` (15; two take 4 s of real waiting), `stub_defaults.rs` (13), `script_parse.rs` (4), `test-tools/src/driver/tests.rs`, `src/state.rs` (12) | `test-tools/src/lib.rs:1`: "Test tooling ... Dev-only". Tests the stub and the accessibility driver, not the settings client (those are `desktop/settings/tests/*`, kept). |
| A3d test data and helpers | 15, 2.5 | `shared/testdb` `tests/test_db.rs` (5), `decoder/tests/container` `deflate::tests`, `marker::tests` (6; helpers of the Docker suite), `sync-core-wasm/tests/vectors.rs:61,94,114` (vector file size and completeness, a seeded diff of the gate), `shared/names/tests/corpus.rs:65` (the corpus has 40 cases per profile) | Tests of test helpers, of the test database clone, or of the size of a test data file. |
| A4 third-party, OS, language | 5, 2.9 | `shared/ids_hashing/tests/tokens.rs:10` (a million random tokens never collide: the OS random generator), `shared/names/tests/key.rs:89,74` (digest of the whole Unicode fold table pins the library version; two version constants), `shared/names/tests/perf.rs:26` (debug build asserts a string is under 255 bytes: placeholder for a release-only timing test), `desktop/daemon/tests/platform_fs_names.rs:213` (does the kernel have `openat2`) | Testing a dependency or the kernel. `fold_table_digest...` is a tripwire for a Unicode crate bump; owner may prefer to keep it as a gate. |
| A5 timing budgets | 4, 0.1 | `shared/config/tests/robustness.rs:70` (load under 50 ms), `shared/observability/tests/metrics.rs` `nfr_a_disabled_level_event_costs_microseconds`, `nfr_five_thousand_series_render_quickly`, `sync-core-proto/tests/planner_cost.rs:1` (50 microseconds per call) | Hardware performance budgets; the owner waived the perf tier on 2026-12-02 (Round 4). |

Subtotal A: 313 tests, about 79.8 s (with D: 335 tests, 82.4 s).

## 4. Other over-testing (only where the AC text does not name the number)

- `sync-core-proto/tests/planner_property.rs:1` `planner_property`: one test, 13.9 s, 20 seeds x 1,000 runs (20,000 planner runs). The AC text found (AC-1, AC-4, IT-13-1) does not name the number; the doc comment fixes it as a time budget. Candidate: keep the test, cut to 2 seeds x 1,000 (about 12 s saved). Not counted in the totals.
- `shared/config/tests/robustness.rs:77` `load_never_panics_on_random_environment_maps`: 3,000 random loads x 3 readers, 4.4 s; 300 loads find the same panics. Not counted.
- `shared/names/tests/properties.rs:81` `name_key_is_idempotent` (0.43 s, 3,000 random names): covered by the exhaustive `key.rs:108` `key_is_idempotent_for_every_scalar` (1.6 s) plus `key.rs:117` cased scalars with combining marks. Candidate removal of `properties.rs:81` only; not counted (unsure).
- `decoder/tests/video_transcode.rs:319,324` the two saturating-clip tests (14.9 s and 19.8 s) are one-line wrappers of `assert_saturating_clip_is_held` (4 s 1080p and 20 s 720p). The only AC text (AC-11) says "at most 10 Mbit/s", no clip length. Candidate: one table test, owner may drop the 20 s clip (about 19.8 s). Not counted (needs a case dropped).

## Unsure (not counted)

- `decoder/tests/video_kills.rs` `a_real_encode_stopped_mid_run_is_killed_as_stalled...` (14.5 s) and `a_real_encode_past_the_wall_limit...` (12.5 s) versus `decoder/src/process/tests/ffmpeg.rs:148` (real ffmpeg stalled, 5.4 s) and `process/tests/kills.rs` (synthetic stall and wall kills, 3-4 s): same kill rules at two levels; the runner-level tests add "answer is `LimitExceeded` or stalled, runner exits with 3, work dir removed".
- `sync-core/tests/connect_transport.rs` (TLS 1.2 only refused, no h2 refused, wrong CA refused, 5 tests) and `connect_h2_settings.rs`: our client TLS settings asserted through a real handshake; mostly rustls behaviour.
- `mobile_backup/src/checkpoint/tests/mod.rs`: `the_database_runs_in_wal_mode_with_full_synchronous_writes`, `ten_sigkills_of_a_writing_process...` (1.9 s), `fifty_thousand_filled_asset_rows_fit_in_ten_megabytes...`: SQLite behaviour behind our checkpoint design.
- `desktop/daemon/tests/platform_fs_inspect.rs:103,212` (inode ids stable across renames, `read_at` returns whole blocks), `platform_fs_trash.rs`: thin wrappers of the OS filesystem; the traversal/symlink refusal tests are our logic and stay.
- `sc_clock/tests/no_alloc.rs`, `sc_error/tests/no_alloc.rs`, `sc_observability/tests/logging_global.rs`: allocation counts and a tracing global.
- `shared/config/tests/rules.rs:192` `ac5_below_floor_is_accepted_in_test_and_forbidden_in_production`: asserts the accepted value is stored (`10 s`), which the sweep does not; `secrets.rs:181` `a_plain_variable_of_a_secret_is_refused_naming_the_file_form` adds "the planted value is not in the message" over `secrets.rs:215`; `table.rs:309` `duration_ranges_cover_the_helper_table_floors_and_ceilings` pins a copy of the table (change detector).
- `sync-core-proto/tests/dto.rs:286` `session_tokens_decode_the_server_answer_and_refuse_the_old_shape` versus `sync-core/tests/token_wire.rs:35` (same JSON shapes, one unit, one through the scripted server; the second adds the `ProtocolViolation` mapping).
- Plain-HTTP refusal at three layers (see section 1) and "no secret in logs or URLs" at three layers (`sync-core/tests/request_secrets.rs:59`, `token_secrets.rs:38`, `wire_table_property.rs`).
- `decoder/tests/video_jobs.rs:... a_video_probe_reports_the_facts_an_independent_ffprobe_reports` (0.67 s): probe_facts case 1 covers it; extras (no audio, duration 2.9-3.1 s) not checked in the case test.

## Totals

| | Tests | Seconds (under load) |
|---|---:|---:|
| Proposed removals, owner approval needed: section 1 (22) + section 3 (313) | **335** | **82.4** |
| Proposed merges, no approval needed (section 2) | 42 -> 12, **30 tests saved** | about **13** (5.9 of it only if the 300-asset case drops to 100) |
| Estimated total | **365 of 1,917 in scope** (19%) | about **95 of 637.8** (15%) |

The removal count is computed by script from `run2_times.txt` as the union of the name patterns of each group (335 distinct tests, no overlap between groups). Most of the saved time is in a few places: `worker/tests/crate_graph.rs` + `clock_poll_release.rs` (23.7 s, they build binaries), the settings stub tests (13 s), the fixture tests (7.9 s), `vault-core` crate graph (6 s), and merges M4, M5, M9.

How far the review went: the bodies of every test named above were read. The rest of the scope was reviewed by test name and doc comment only (for example `sync-core` upload/tree/token tests, `worker` slot-loop and API tests, `sunnycloud-daemon` auth/delete-guard/local-index tests, `sc_db`, `sc_audit`, `decoder` image and video media tests). Those looked like distinct behaviour, but a second pass could find more merges. Not in the timing file, so not counted: `sync-core/tests/real_stack`, `uniffi_callbacks.rs`, the decoder Docker `container` suite, `decoder/tests/self_abort.rs`, `desktop/settings/tests/trust_windows.rs`, `window_driver.rs`.
