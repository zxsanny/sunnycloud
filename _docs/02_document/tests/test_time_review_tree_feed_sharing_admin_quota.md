# Test review: 02_tree, 05_sync_feed, 06_sharing, 07_admin, 07a_quota, server pipelines and janitors

Read-only review, 2026-12-02. Nothing was run. Seconds come from `run2_times.txt` (measured under load, ranking only). Test bodies were read for every test named below; tests I only skimmed by name are listed under "unsure" or left out. Line numbers are the `fn` line (the `#[test]` attribute is one line above).

Scope size: 670 tests, about 969 s of summed test time (tree 195 / 343 s, sync_feed 113 / 137 s, sharing 137 / 120 s, admin 108 / 175 s, quota 69 / 104 s, server pipeline_* 28 / 77 s, janitor_* 20 / 13 s).

Fixed cost per DB test: every DB test clones a database. The fastest DB tests here run 0.5 to 1.3 s (for example `tree constraints names_at_the_limits_are_accepted` 0.504 s, `quota migration runtime_role_has_dml_privileges_only` 1.037 s), so I count 0.6 to 1.3 s saved per DB clone avoided.

## Per-binary table

Verdict key: KEEP = core logic, no change; MERGE = table-driven merge allowed; SHRINK = fewer iterations, same assertions; CUT = removal candidates inside (needs owner approval).

| Binary | Tests | Sum s | Verdict |
|---|---:|---:|---|
| tree::tree reader_listing | 3 | 53.3 | MERGE 2 ds02 tests (10,000-row seed done 3 times), CUT planner test |
| tree::tree publish_concurrency | 1 | 37.8 | SHRINK 100 -> 10 repetitions |
| tree::tree reader_revisions | 8 | 23.0 | CUT 2 (index plan, 200 ms budget) |
| tree::tree real_dangling / real_erase / real_thumbs / real_guard | 4 | 26.6 | CUT all 4 (duplicates of fake-port twins) |
| tree::tree path_and_device | 5 | 14.9 | CUT 1 (index plan) |
| tree::tree lifecycle_erase | 2 | 11.7 | KEEP |
| tree::tree publish_batch | 3 | 15.9 | SHRINK 300 -> 50 publishes |
| tree::tree mutation_moves | 8 | 11.9 | KEEP (note: 30-level test has a 100 ms budget, see 4) |
| tree::tree mutation_* (names 4, noop 4, delete 6, concurrency 2) | 16 | 21.0 | MERGE names 4->1, noop 4->1 |
| tree::tree migration | 6 | 7.2 | CUT 6 (Postgres catalog shape) |
| tree::tree keys / constraints | 15 | 12.4 | MERGE 7->2 and 8->2 |
| tree::tree rls | 6 | 4.5 | CUT 1 (policy text), MERGE 5->1 |
| tree::tree retry | 6 | 5.1 | MERGE 5->1 (real deadlock test stays) |
| tree::tree race_move_edit | 2 | 6.9 | SHRINK 500 -> 50 iterations |
| tree::tree usage_concurrency, usage_deltas | 5 | 8.8 | KEEP (AC-74 demands 1,000 operations) |
| tree::tree vault_moves | 5 | 5.6 | MERGE 2->1 |
| tree::tree real_effects | 3 | 4.0 | UNSURE |
| tree::tree other (publish_*, restore_*, reader_lookups/thumbs, maintenance_*, lifecycle_*, vault_*, security_*, config, errors, acceptance_stale_edit) | 89 | about 86 | KEEP |
| tree::janitor_log, tree unit | 22 | 0.2 | KEEP |
| sync-feed::feed (92 tests, 25 files) | 92 | 108.0 | CUT 10 (7 catalog/grant tests, 1 plan test, 2 duplicates), MERGE rls 7->2, errors 3->1, scoping 2->1, SHRINK stamp/scoping |
| sync-feed::hold_exhaustion | 1 | 16.8 | SHRINK 1,000/10,000 reads -> 20 / 5x10 |
| sync-feed::via_tree | 5 | 7.2 | CUT 2 (concurrent), UNSURE 3 |
| sync-feed other (log tests 4, notifier_lifecycle 2, unit 9) | 15 | about 3.5 | CUT 1 (RSS test), rest KEEP |
| sharing::share_security | 11 | 40.1 | SHRINK enumeration and token_strength, CUT 5 test-helper/duplicate tests |
| sharing::sharing | 87 | 60.4 | CUT 5, MERGE rls 6->1 |
| sharing::share_perf | 6 | 12.6 | CUT all 6 |
| sharing::share_abuse | 10 | 7.0 | CUT 1 (harness self-test copy) |
| sharing unit | 23 | 0.3 | KEEP |
| admin::last_admin_races | 3 | 44.2 | SHRINK delayed test 100 -> 5 rounds |
| admin::purger | 10 | 43.1 | CUT 1 (it_07_11), rest KEEP |
| admin::purger_logs | 10 | 22.7 | MERGE 7->1 |
| admin::health | 10 | 11.6 | MERGE 10->3 |
| admin::admin_perf | 3 | 9.5 | CUT 2, KEEP the statement-count test |
| admin::user_* (7 files) | 24 | 25.2 | KEEP |
| admin::construction | 6 | 3.4 | CUT 6 |
| admin::admin_security | 2 | 1.8 | CUT 2 (duplicates) |
| admin::admin_acceptance, deletion_request, dev_seed, others | about 28 | about 15 | KEEP (dev_seed UNSURE) |
| quota::perf_hot_row | 1 | 9.4 | CUT |
| quota::recompute | 6 | 12.3 | MERGE 5->1 |
| quota::ledger_locks | 5 | 8.6 | MERGE 5->2 |
| quota::concurrency | 4 | 7.4 | CUT 1 (test of the test probe) |
| quota::migration, security_roles | 8 | 7.8 | CUT 6 |
| quota::rls | 6 | 4.7 | MERGE 5->1 |
| quota::security_inputs | 4 | 2.5 | MERGE 4->2 |
| quota other (ledger 10, lifecycle, limits, views, logs, errors...) | about 25 | about 47 | KEEP (ledger: merge 2->1) |
| server::pipeline_tree_conflicts | 7 | 28.5 | CUT all 7 |
| server::pipeline_tree_feed | 1 | 1.0 | CUT |
| server::pipeline_change_feed | 6 | 31.4 | CUT 5, UNSURE 1 |
| server::pipeline_realtime | 14 | 16.0 | CUT 8, UNSURE 6 |
| server::janitor_scheduler | 8 | 5.1 | CUT 1 (real-clock gaps) |
| server::janitor_locks | 1 | 4.0 | CUT |
| server::janitor_audit | 4 | 3.5 | MERGE 4->2 |
| server::janitor_grid, janitor_ops | 7 | 0.4 | KEEP |

## 1. Duplicate coverage (removal candidates, need owner approval)

"Residual" = what the removed test asserts that the kept test does not.

### 1a. server pipeline_tree_conflicts.rs (7 tests, 28.5 s), real binary over HTTP

All seven restate tree component tests; the HTTP error mapping they also touch is covered by `11_http_api/tests/it/errors/{status,cases,extras}.rs` and `datapath/{tree,commits}.rs`.

| Remove | s | Already proved by | Ids | Residual |
|---|---:|---|---|---|
| pipeline_tree_conflicts.rs:364 `ac74_usage_stays_exact...1000_concurrent_commits_edits_and_deletes` | 19.098 | tree/usage_concurrency.rs:222 (4.518 s, same 1,000-op mix on the real 07a ledger: usage = live bytes, never above limit, quota reached, reaped entries) and 07a_quota/tests/concurrency.rs:50 (2.066 s) | AC-74, NFT-RES-38, IT-02-15 | HTTP 507 `quota_exceeded` mapping (http_api errors/cases.rs) |
| :295 `ac70_a_move_of_the_folder_racing_an_edit...` (20 rounds) | 4.637 | tree/race_move_edit.rs:360 (4.793 s, 500 iterations with forced orderings) | AC-70, IT-02-14 | none |
| :34 `ac1_a_stale_edit_becomes_current...` | 1.064 | tree/publish_conflicts.rs:48 + tree/acceptance_stale_edit.rs:49 (conflict copy named for the late device) | AC-8, IT-02-6, AT-02-1 | download of the copy's bytes (04 blobstore) |
| :83 `ac2_an_edit_revives_a_deleted_file...` | 1.056 | tree/publish_revival.rs:32 + tree/mutation_delete.rs:34 (stale base refused, repeat is no change) | AC-8, IT-02-8, AC-6 | 409 `edited_since` code (tree/errors.rs:33 maps every variant; http_api errors) |
| :151 `ac3_a_case_collision_gets_the_server_name...` | 0.810 | tree/mutation_names.rs:93,120; tree/mutation_moves.rs:95,155,290; tree/publish_conflicts.rs:128 | AC-42, IT-02-1, IT-02-7 | none |
| :206 `ac3_g1_an_nfd_spelling...` | 0.836 | tree/mutation_names.rs:120 (NFD vs NFC) + publish_conflicts.rs:128 | G-1 | none |
| :245 `ac4_a_delete_with_its_current_base...retention` | 0.968 | tree/usage_deltas.rs:84 (asserts size released once and `gc_row == ("deleted", START+retention)` at :71-78) + mutation_delete.rs:34 | IT-02-4, AC-30 | feed carries one tombstone: mutation_delete.rs:137 (AC-7) |

### 1b. server pipeline_tree_feed.rs (1 test, 0.963 s)

`:17 ac5_a_folder_create_and_a_rename_each_advance_the_feed_by_one_and_name_the_node`. Already proved by tree/mutation_moves.rs:42 `stamped_once`, used by every create/rename/move test ("feed delta of AC-7 on every call"). Residual: none.

### 1c. server pipeline_change_feed.rs (6 tests, 31.4 s)

| Remove | s | Already proved by | Residual |
|---|---:|---|---|
| :81 `ac2_with_no_change_a_short_wait_ends_in_an_empty_page_and_parked_polls_hold_no_connection` | 17.991 (waits 15 s parked polls) | 05 feed/hold_wake.rs:77 (100 parked holds use no connection, pool of 4) and hold_wake.rs "an_unchanged_hold_returns_an_empty_page_with_the_same_cursor_when_its_wait_expires" (1.217 s) | none |
| :132 `ac3_an_unknown_epoch_a_seq_above_head...410` | 1.206 | feed/read.rs "cursors_are_judged_against_epoch_horizon_and_counter" (1.157 s), feed/cursor.rs, feed/horizon.rs; wire 410 `resync_required`: http_api datapath/feed.rs:182, errors/extras.rs | none |
| :164 `ac4_revoking_the_session_and_the_device_ends_their_held_polls_with_401` | 3.573 | feed/hold_revalidate.rs:18 (1.173 s), feed/security_revoked.rs (1.292 s) | the 5 s bound is a wall-clock budget |
| :201 `ac5_sigterm_returns_held_polls_as_empty_pages...` | 1.959 | feed/hold_wake.rs:182 (shutdown returns 130 holds as empty pages with cursors) | process exit code 0 (infrastructure) |
| :273 `ac69_fifty_concurrent_commits_read_back_from_cursor_0...` | 5.318 | tree/publish_concurrency.rs:208 (same 50 writers, reader pages of 7), feed/via_tree/concurrent.rs:120,159, feed/stamp_concurrency.rs:99 | mixed large-upload + batch routes over HTTP (03 transfer tests own that) |

Unsure (not counted): `:41 ac1_a_commit_by_device_a_wakes_device_b_within_5_s` (1.374 s). Component twins: feed/hold_wake.rs:98, via_tree/wake.rs. It is the only test where a real commit over HTTP wakes a parked poll; keep as the single smoke if the owner wants one.

### 1d. server pipeline_realtime.rs (14 tests, 16.0 s): 8 duplicates of `11_http_api/tests/it/realtime/*`

Component twins use the real feed plus fake ports and assert the same frames and close codes.

| Remove | s | Twin in 11_http_api/tests/it/realtime |
|---|---:|---|
| :156 rt05 cookie handshake needs public origin | 0.743 | handshake.rs "a_cookie_handshake_whose_origin_is_not_the_public_one_is_403", "sec_fetch_site_alone_does_not_stand_in_for_the_origin" |
| :195 rt06 revoke closes with 4401 within 5 s | 2.742 | session.rs "a_revoked_session_a_busy_hold_and_a_fault_close_with_their_codes" |
| :226 rt07 ninth socket is 429 until one closes | 0.527 | handshake.rs "the_socket_after_the_cap_is_429_with_a_retry_after_and_a_closed_one_frees_its_slot" |
| :263 rt07b hold cap below socket cap closes with 1013 | 1.107 | session.rs (busy hold close code, same test as rt06) |
| :283 rt08 epoch/seq-ahead/horizon are resets | 0.848 | session.rs "a_resume_point_the_feed_refuses_is_a_reset_with_the_head_and_a_new_subscribe_works"; also pipeline_change_feed ac3 |
| :318 rt09 1002 / 1003 / 1009 | 0.690 | session.rs "frames_that_are_not_client_frames_close_with_1002_and_text_with_1003", "a_message_above_the_limit_closes_with_1009_and_the_server_keeps_serving" |
| :350 rt14 SIGTERM closes with 1001 | 0.929 | session.rs "the_shutdown_signal_closes_every_socket_with_1001" |
| :464 rt13c preview event reaches only the owner | 1.869 | thumbs.rs "a_preview_of_another_account_is_not_pushed" |

Unsure (kept): rt01, rt02, rt03, rt04, rt13, rt13b (6 tests, about 5.2 s). rt03 (`:107`) is the twin of http_api session.rs "a_page_becomes_one_frame_per_node_the_last_of_each_seq_marked_end" and rt02 of "a_subscribe_starts_the_held_read_at_its_resume_point"; they differ only in using a real commit instead of a fake page. rt01 (equal to node and to the changes item) and rt13/rt13b (shared preview notifier from the real queue and store, the AC-6 wiring proof) have no component twin.

### 1e. server janitor_*.rs

| Remove | s | Already proved by | Residual |
|---|---:|---|---|
| janitor_scheduler.rs:65 `cycles_start_200_ms_plus_minus_100_ms_apart_on_the_system_clock` | 3.015 | :34 `cycles_start_one_interval_apart_on_a_manual_clock` (exact 200 ms gaps, 10 cycles); failing_and_panicking_cycles... (:84) asserts the same gap window again | wall-clock jitter bound (hardware) |
| janitor_locks.rs:17 `no_advisory_lock_is_held_while_a_database_janitor_cycles` | 3.956 | The scheduler owns no database handle (it only gets `Janitor` trait objects, janitor_scheduler.rs), so "no leader lock" cannot be taken by it; the sampled thing is `pg_locks` (Postgres). 100 samples x 2 ms plus a 5 ms cycle loop | none of our logic |

### 1f. Tree: real-port twins of fake-port tests

| Remove | s | Already proved by | Ids | Residual |
|---|---:|---|---|---|
| tree/real_dangling.rs:43 (300 publishes through real 03 `commit_upload`) | 17.303 | tree/publish_batch.rs:197 (12.050 s, 300 publishes, same two SQL probes `DANGLING` and `COMMITTED_WITHOUT_REVISION`, same fault kinds); 03_transfer tests cite NFT-RES-34 (commit_ports.rs) | AC-68, NFT-RES-34, IT-02-12 | that 03's own blob effect makes the failure; owned by 03 tests |
| tree/real_erase.rs:22 (1,000 nodes erased to zero with real 01/04) | 6.884 | tree/lifecycle_erase.rs:61,105 ("IT-02-23 with the real 04 queue and sweeper": remaining never grows, restart, 0 only after sweeper) | AC-27, IT-02-23, NFT-RES-30 | real 01 `begin_deletion` (01 tests) |
| tree/real_thumbs.rs:100 | 1.311 | tree/reader_thumbs.rs:142 (one source call per page, image/video hashes only) and :179 (states land on items) | IT-02-16 | real 08 source (08 tests) |
| tree/real_guard.rs:18 | 1.151 | tree/mutation_delete.rs:196 and publish_outcomes "an_account_that_is_not_active_is_refused_whole" (1.306 s) | IT-02-10 | real 01 guard (01 tests) |

Unsure (not counted): tree/real_effects.rs:57,118,159 (4.0 s) run 03's real effects and 08's media effect around `publish`; the ordering and rollback they assert are covered with fake effects by publish_protocol.rs:31 and the savepoint tests, but they prove the shared contract of 03 and 08 effects.

### 1g. Sync feed

| Remove | s | Already proved by | Residual |
|---|---:|---|---|
| feed/via_tree/concurrent.rs:120 and :159 | 1.492 + 1.680 | tree/publish_concurrency.rs:208 (round A 50 new files, round B 50 x 2 updates, same reader, page 7, same expectations incl. "each file once at its last commit") | none |
| feed/epoch_doctor.rs:66 `the_four_marker_states_of_a_real_database_give_fail_fail_ok_ok` | 3.014 (4 DB clones) | :15 `the_level_table_is_fail_fail_ok_ok` (same four cases through `epoch_findings`) + epoch_admin.rs "marker_status_of_an_empty_install_is_epoch_zero_and_absent", "rows_with_different_epochs_all_take_one_epoch_above_the_highest" | that `marker_status()` feeds `epoch_findings` (a one-line join) |
| feed/read.rs:371 `a_cursor_of_another_account_reads_nothing_of_it` | 1.257 | feed/security_scoping.rs:70 (B with A's cursors gets only its own items/head) | none |
| notifier_lifecycle.rs:33 (100,000 notifies, RSS <= 5 MB, < 200 ms) | 0.017 | in-crate notifier.rs tests "a_notify_without_waiters_leaves_no_entry", "the_entry_is_removed_when_the_last_waiter_leaves" prove the no-state rule; RSS and 200 ms are process/hardware budgets | none |

### 1h. Sharing

| Remove | s | Already proved by | Residual |
|---|---:|---|---|
| share_perf/missing_uniformity.rs:115 | 6.530 | sharing/visitor_open.rs:78 `every_dead_case_and_every_malformed_token_is_the_same_not_found` (0.788 s) and visitor_statements.rs:29 (same statements for the five dead cases) | prints medians, not judged |
| share_perf/open_mix.rs:187 | 2.815 | visitor_open.rs, visitor_grant.rs:329,357 (each answer checked against its link), visitor_derived.rs | "few connections" (pool, infrastructure) |
| share_perf/password_flood.rs:231 | 2.810 | visitor_password.rs:182 `at_most_the_configured_number_of_checks_run_at_once`, share_abuse/password_limit.rs:128 (50 parallel attempts), :21 | CPU/permits peak |
| sharing/visitor_grant.rs:253 `a_thousand_mutated_grants_are_refused_on_both_links` | 6.970 | in-crate grant.rs:125 (every bit of the value flipped = `GRANT_VALUE_LEN*8` mutants, changed expiry, other key), :160 (empty/oversized/truncated), visitor_grant.rs:158 (a grant opens only its own link) | the +-1..330 microsecond expiry shifts (HMAC covers the expiry bytes; grant.rs:125 changes the expiry once) |
| sharing/visitor_grant.rs:288 `a_near_valid_grant_is_refused_as_fast_as_an_invalid_one` | 1.621 | grant.rs `the_tag_comparison_is_the_constant_time_helper` (0.017 s) | 101-round wall-clock timing comparison (flaky by nature) |
| sharing/acceptance.rs:115 `at_06_2_a_password_link_limits_wrong_guesses...` | 0.695 | share_abuse/password_limit.rs:64 (limited before any check, granted after the window) and :21 (10 wrong then limited) + visitor_password.rs "the_right_password_gives_a_grant_for_the_ttl" | none (AC-20 numbers 10 / window asserted in both) |
| harness self-test copies: share_abuse/harness `each_harness_has_its_own_limiter...` (0.581), share_security (0.518), share_perf (0.469) | 1.568 | The same source file sharing/harness.rs:228 is `#[path]`-included into 4 binaries, so one test runs 4 times (the copy in `sharing` stays) | none |

Unsure (kept): sharing/acceptance.rs:at_06_1 and at_06_3 (walkthroughs of visitor_content.rs "the_link_follows_renames_and_moves_and_is_not_found_right_after_the_delete" and owner/visitor tests; they chain edit, rename, move, delete on one link).

### 1i. Admin

| Remove | s | Already proved by | Residual |
|---|---:|---|---|
| purger/budget.rs:25 `it_07_11_cycles_stop_at_the_budget_with_batches_of_50...` (5,000-file seed) | 10.832 | purger/walk.rs:57 `run_cycle_stops_at_the_budget_and_the_next_cycles_resume` (0.455 s, budget logic) + purger/drain.rs:81 (end state, order, batch) + file's own comment "the end state equals IT-07-9's" | IT-07-11 AC-3: no call above limit 50 and no transaction open for 1 s (wall-clock) |
| admin_perf/purge_load.rs:341 `pt_07_2_functional_large_account_purge...` | 4.606 | drain.rs:81 + admin_acceptance/nothing_left.rs (leaves nothing, other accounts keep theirs) | concurrent commits of other accounts during purge (03 tests), timings printed not judged |
| admin_perf/listing.rs:219 `pt_07_1_functional_four_callers_page_500_accounts...` | 3.717 | user_list.rs "every_account_appears_exactly_once_and_a_second_run_gives_the_same_order" (1.493 s), "a_page_never_asks_for_more_than_500_rows" | pool-connection count |
| admin_security.rs:102 `st_07_1_a_user_session_and_an_admin_device_token_are_forbidden...` | 1.090 | user_forbidden.rs:25 (same four operations x user session/admin device token, nothing changes), user_unknown.rs:11, health.rs "a_user_session_and_an_admin_device_token_are_forbidden_and_no_check_runs" | principals come from real 01 authenticator instead of a fixed principal |
| admin_security.rs:180 `at_07_2_the_only_active_admin_survives_every_admin_account_and_operator_path` | 0.680 | last_admin.rs:25 `the_only_active_admin_cannot_be_removed_on_any_path_until_another_admin_exists` (1.000 s) + last_admin_races.rs | none |

### 1j. Quota

| Remove | s | Already proved by | Residual |
|---|---:|---|---|
| perf_hot_row.rs:270 `pt_07a_1_functional_hot_row_loop...` | 9.416 | concurrency.rs:50 (1,000 commit-shaped transactions, exact counters, never above limit) and ledger_race.rs (100 reservations never overshoot); file header: "asserts only what does not depend on the hardware... prints its numbers without judging them" | API-session count bound (pool) |
| concurrency.rs:151 `lock_wait_probe_reports_a_reserve_blocked_by_an_open_reservation` | 1.253 | none needed: it tests the `WaitProbe` helper in support/workload.rs that the other tests use for measuring (ledger_locks.rs:72,82 prove the wait itself) | none |

## 2. Table-driven merges (allowed without approval; every assertion kept)

Count = tests -> 1 (or N), "saved" = DB clones avoided. Seconds are my estimate from the measured per-test fixed cost.

| # | File : lines | Group | Tests -> | DB clones saved | est. s |
|---|---|---|---|---:|---:|
| M1 | tree/reader_listing.rs:39-137 | `ds02_lists_in_ten_default_pages` + `ds02_clamps_the_limit...` both start from `ds02(&tree)` (10,000-row seed, 17.5 s each); only the Act/Assert differ | 2 -> 1 (after the planner test is removed) | 1 seed + clone | 17.5 |
| M2 | tree/mutation_names.rs:9-146 | 4 tests, `Tree::new()` + `create_folder` on the root, tables of names and expected results | 4 -> 1 | 3 | 3.9 |
| M3 | tree/mutation_noop.rs:31-137 | 4 tests, all `update_node` on one folder "Docs": empty update, same name, case-only, errors | 4 -> 1 | 3 | 3.6 |
| M4 | tree/retry.rs:56-139 | 5 tests call `run_retrying` with a scripted closure on `Fixture::new()` (first try ok, one abort, two aborts, business failure, other db failure); real deadlock test (:172) stays | 5 -> 1 | 4 | 2.6 |
| M5 | tree/vault_moves.rs:73-140 | `a_move_into_a_vault...` and `a_move_out_of_a_vault...` same `vault_with_two_folders`, same assert (VaultBoundary, nothing changed) | 2 -> 1 | 1 | 1.1 |
| M6 | tree/constraints.rs:42-419 | 8 tests, same `two_accounts()` and schema-owner raw rows, each probes one rule | 8 -> 2 (nodes, revisions) | 6 | 3.9 |
| M7 | tree/keys.rs:47-266 | 7 tests, same `folder_docs()`; 3 on the name index, 4 on blob/revision keys | 7 -> 2 | 5 | 4.8 |
| M8 | tree/rls.rs:54-196 | 5 scoped read/write tests on `two_accounts()` (after the policy-text test is removed) | 5 -> 1 | 4 | 3.0 |
| M9 | sync_feed feed/rls.rs:42-182 | 7 tests (scoped a, scoped b, no scope, scoped update, unfiltered update, node seq invisible, system policy) on `two_accounts()` | 7 -> 2 | 5 | 6.4 |
| M10 | sharing/rls.rs | 6 tests (a sees a, b sees b, b cannot change/delete, b cannot insert, no scope, system policy) | 6 -> 1 | 5 | 3.6 |
| M11 | quota/rls.rs | 5 tests (system_scope_repo.rs stays alone: CI allowlist file) | 5 -> 1 | 4 | 3.2 |
| M12 | sync_feed feed/errors.rs:~30-131 | `lost_connection_is_the_unexpected_tier_in_all_three_ports` (1.280), `constraint_violation_is_the_unexpected_tier...` (1.378), `account_without_a_feed_row_is_account_feed_missing` (1.142) on one Fixture | 3 -> 1 | 2 | 2.5 |
| M13 | admin/health.rs:38-238 | `every_contributor_is_reported...`, `a_report_of_healthy...`, `a_sleeping_contributor...`, `several_sleeping...`, `answers_within_the_timeout`, `an_unset_timeout...`, `a_failing_contributor...`, `a_degraded_contributor...`: same Act `health(&Operator)` on `Harness::with_health`, only the contributor set and expected report differ; the two auth tests (:240, :264) stay | 10 -> 3 | 7 | 8.1 |
| M14 | admin/purger_logs/resume.rs:26-149 | `failing_round(position, expected)` is already one helper called by 7 tests (hook 0..5 and finalize); each builds a world, 500 files, deletion request. One test iterating positions on one world | 7 -> 1 | 6 (+ shrink FILES, see 4) | 3.0 |
| M15 | quota/ledger_locks.rs:72-188 | `second_reserve_after(commit)` used by 2 tests; `commit_shaped_calls(End)` used by 3 tests | 5 -> 2 | 3 | 5.1 |
| M16 | quota/recompute.rs:16-172 | drift report, repair, equal/one-column drift, repair names one account, not found: all `Harness::new` + `initialized(...)` + `recompute_columns`; the failing-table test (:195) stays | 5 -> 1 | 4 | 8.0 |
| M17 | quota/security_inputs.rs:186-299 | 2 tests call `run_hostile_calls(limit)` (1 GiB vs i64::MAX), 2 call `reserve_under_a_lowered_limit` (account limit vs installation default) | 4 -> 2 | 2 | 1.2 |
| M18 | quota/ledger.rs:179-215 | `account_without_a_limit_uses_the_installation_default` + `account_limit_wins_over_the_default` | 2 -> 1 | 1 | 1.2 |
| M19 | server/janitor_audit.rs:67-138 | retention_zero, store failure, beyond-clock-range: same seeded rows, only the retention/dropped function differ; `cycle_removes_only_rows_older...` stays | 4 -> 2 | 2 | 1.7 |
| M20 | sync_feed feed/security_scoping.rs:70-98 | both start from `a_at_80_b_at_3()` | 2 -> 1 | 1 | 1.4 |

Merge totals: 20 groups, 69 tests saved (counting the M1 seed), about 85 s.

Config tests (tree 10, feed 6, sharing 20, admin 8, quota 5 = 49 tests, 0.01 s each, no database) are table-shaped too; merging them removes test count but saves no time, so I left them out of the totals.

## 3. Tests that do not test our business logic (removal candidates, need approval)

| Group | Tests | s | Reason |
|---|---|---:|---|
| Migration and catalog shape: tree/migration.rs:94,123,158,232,273,313 (up_down_up, every index exists, every constraint exists, RLS enabled not forced, runtime role DML only, role cannot alter/truncate) | 6 | 7.222 | They test that Postgres has the objects the migration file declares and that Postgres grants work. Behaviour of the constraints is covered by their use in every service test and by merged constraints.rs (kept). |
| tree/rls.rs:201 `the_policies_have_the_text_of_the_identity_tables_and_no_force` | 1 | 0.708 | Compares policy text with another table's policy text: shape of schema text. |
| sync_feed feed/migration.rs (up_down_up, sorts after tree migration, runtime role DML only, columns and key, counters default zero, node starts seq zero) + feed/rls.rs `runtime_role_cannot_alter_or_truncate_the_table` | 7 | 8.536 | Same as above: catalog and grants. `feed_row_of_an_unknown_account_or_of_a_deleted_account_is_refused` (FK rule) stays. |
| sharing/migration.rs (up_down_up, runtime role DML, RLS enabled, two indexes) + sharing/rls.rs `runtime_role_cannot_alter_drop_truncate_or_index_the_table` | 5 | 2.633 | Same. Unique token hash, 32-byte hash and cross-account FK tests stay. |
| quota/migration.rs (up_down_up, runtime role DML, runtime role cannot alter/truncate, counters default zero) + quota/security_roles.rs (2 tests, runtime role cannot drop a constraint or truncate) | 6 | 5.634 | Same. Non-negative check and unknown-account FK tests stay. |
| Query-plan tests: tree/reader_listing.rs:138 (17.921), reader_revisions.rs:97 (5.774), path_and_device.rs:243 (4.117), sync_feed feed/read_plan.rs:70 (2.159) | 4 | 29.971 | They run `EXPLAIN` and assert Postgres chooses `Index Scan using nodes_parent_name_key` and no `Seq Scan`: the planner, not our code. The listing and lookup behaviour is asserted by the other tests of the same files. |
| tree/real_dangling.rs, real_erase.rs, real_thumbs.rs, real_guard.rs | 4 | 26.649 | Integration with real 01/03/04/08 (see 1f). |
| admin/construction.rs:69,92,110,153,169,191 | 6 | 3.430 | Five assert that a constructor stores the objects given to it (`same_object(service.accounts(), &accounts)`), through getters that appear to exist for these tests; two of them pay a database clone for it. The sixth (:191) reads `src/*.rs` and greps for `static`, `OnceLock`, `thread_local`: the shape of source text. |
| sharing/visitor_statements.rs:197,217 | 2 | 0.044 | Read crate source text ("only one system-scope path", "never reaches Argon2"). |
| sharing/share_security/chi_square.rs (3 tests), corpora.rs (2), share_perf/corpora.rs (2) | 7 | 0.077 | Tests of the test helpers (chi-square critical value, corpus generator). |
| sharing token_strength chi-square part (token_strength.rs:122, the uniformity assertion) | (inside 1 test) | | Checks that OS random bytes look uniform: tests the `rand` crate/OS. Shrunk in 4, not removed as a whole. |
| quota/concurrency.rs:151, admin/purger test of probes, sharing harness copies | counted in 1h and 1j | | Tests of test helpers. |
| sync_feed notifier_lifecycle.rs:33 | 1 | 0.017 | RSS and 200 ms budget of a map (see 1g). |
| tree/reader_revisions.rs:291 `doctor_describes_1000_nested_blobs_within_200_ms` | 1 | 2.823 | Wall-clock budget; the paths of `describe_blobs` are asserted by :175 and :234. Waived perf class (Round 4). |
| share_perf (6), quota perf_hot_row (1), admin_perf load tests (2) | counted in 1h, 1j, 1i | | The perf tier minus budgets; they print times and are not judged. |

Unsure (not counted anywhere): tests of log line content (tree/janitor_log.rs, sync_feed epoch_bump_log, feed_log_audit, missing_row_log, hold_missed_wake_log, quota limit_log, recompute_log, ledger_warn, sharing share_abuse logs/trip_audit, admin purger_logs/alert; about 12 tests, 15 s): they check audit and log events we emit, which is our output but observability, not product logic. admin dev_seed (3 tests, 3.1 s): development tooling. Postgres-constraint behaviour (tree constraints.rs, keys.rs, rls.rs, security_rls.rs, security_idor.rs and the RLS tests of the other crates): they probe our own DDL and tenant isolation; I merge them in section 2 and do not propose removal.

## 4. Other over-testing: iteration counts that no acceptance criterion demands

SHRINK keeps every assertion; the test count does not change. AC text checked in `_docs/00_problem/acceptance_criteria.md`.

| Test (file:line) | Now | Proposed | est. s saved | Why the number is not required |
|---|---|---|---:|---|
| admin/last_admin_races.rs:240 `with_a_delay_after_the_lock...` | 100 rounds x 200 ms delay | 5 rounds | 39 | AC-23 says "cannot be demoted"; ST-07-3 only says "run IT-07-4 with a 200 ms delay". The delay makes each round deterministic: one round proves the lock ordering. The undelayed 100-round test (:162, 1.2 s) stays. |
| tree/publish_concurrency.rs:208 | 100 repetitions of 50 writers | 10 | 34 | AC-69: "50 concurrent commits"; no repetition count. |
| tree/publish_batch.rs:197 | 300 publishes | 50 | 10 | AC-68 / NFT-RES-34 name no count; fixed seed makes it deterministic. |
| sync_feed feed/stamp_concurrency.rs:99 | 100 rounds | 10 | 6.8 | same AC-69. |
| tree/race_move_edit.rs:360 | 500 iterations | 50 | 4.3 | AC-70 names none. |
| sharing/share_security/enumeration.rs:24 | 10,000 guesses (101 per minute step, 99 minutes on a manual clock) | 404 guesses (4 minutes) | 22 | AC-20 says 100 invalid tokens per minute per address; the 10,000 appears only in ST-06-3 text. The 100/101 limit is also asserted in share_abuse/token_limit.rs:18. |
| sharing/share_security/token_strength.rs:122 | 10,000 links, chi-square | 500 links, drop chi-square and the first-character count | 13 | AC-12 requires hashed tokens, at least 128 bits; NFT-SEC-16 step 2 says 10,000 but the assertion is "no duplicates, 256 bits". |
| sync_feed hold_exhaustion.rs:225 | 1,000 reads x 1 principal, 100 x 100 principals, RSS <= 32 MB | 20 reads x 1 principal, 5 x 10 principals, drop the RSS assertion | 16 | The cap-per-principal logic is hold_limit.rs:14; "others unaffected" and "no connection held" are kept. The RSS assertion is a process-memory budget and needs owner approval to drop. |
| sync_feed feed/security_scoping.rs:98 | 1,000 random cursor pairs | 100 | 2 | A fixed-seed fuzz of three conditions already enumerated in feed/cursor.rs and :70. |
| admin purger_logs/resume.rs:26 and drain.rs | 500-file accounts | 50 files | est. 8 | AC-27 names no file count; DS-23's 300 files stay in nothing_left.rs. Estimate only. |
| tree/mutation_moves.rs:185 | 30-level cycle with `elapsed < 100 ms` | merge the 30-level cycle into :155, drop the 100 ms line | 1.9 | Wall-clock budget (waived class); the cycle result is the same. Dropping the timing needs approval. |

Shrink total: about 149 s firm, plus about 8 s estimated.

## Totals

- **Removal candidates (need owner approval): 93 tests, about 226 s of summed test time.**
  - server pipelines and janitors 23 tests (75.9 s): pipeline_tree_conflicts 7, pipeline_tree_feed 1, pipeline_change_feed 5, pipeline_realtime 8, janitor_scheduler 1, janitor_locks 1.
  - Postgres shape and planner tests 29 (54.7 s): migration/catalog/grant/policy-text 25 tests 24.7 s, plan tests 4 tests 30.0 s.
  - tree real-port twins 4 (26.6 s) and the 200 ms budget test 1 (2.8 s).
  - admin 11 (24.4 s), quota perf and probe 2 (10.7 s), sharing 18 (23.2 s), sync_feed duplicates 5 (7.5 s).
- **Merges (allowed without approval): 20 groups, 69 tests saved, about 85 s.**
- **Shrinks (iteration counts, same assertions): 11 tests changed, 0 removed, about 149 s plus about 8 s estimated.**
- Combined: 162 of 670 tests (24%) removed or folded; about 311 s of the 969 s summed test time, or about 470 s with the shrinks.
- Caveats: the seconds are summed per-test times under load, not wall-clock of the suite (tests run in parallel); merge and shrink seconds are estimates from the per-test fixed cost. The removal list in 1c to 1e removes the real-binary tests for behaviour that stays covered by the component tests of 05, 02 and 11_http_api; the only wire-level facts lost are the real-process ones (exit code 0 on SIGTERM, real commit waking a real HTTP poll if ac1 is also cut).
