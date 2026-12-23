# Feature assessment — loop 10

loop: 10
feature: google-drive-import
rounds: 2
verdict: COMPLETE
report_of_round: 2

## Round 1

**Date**: 2026-12-20
**Implement pass**: batches 276..283 (AZ-4722..AZ-4726); batch reports `_docs/03_implementation/batch_27{6..9}_loop10_report.md`, `batch_28{0..3}_loop10_report.md` (no separate implementation report this loop)
**Verdict**: CLARIFY — 28 covered / 1 out-of-scope / 0 gap-clear / 3 gap-unclear

Intent baseline: the epic's queue item `_docs/02_tasks/backlog/google-drive-import.md` (Problem, Outcome 1-4, Acceptance
checks, Constraints) and the five task specs in `_docs/02_tasks/done/`. The acceptance checks are unit tests of core
logic only (owner, 2026-12-02), so a row without its own check cites the outcome line it serves.

### Coverage matrix

| id | scenario | status | evidence | source |
|----|----------|--------|----------|--------|
| S1 | Connect: Google's sign-in, read-only access, back to "Connected as name@gmail.com" | covered | AZ-4722 AC-1; `01_identity/tests/google_drive.rs::the_consent_url_asks_for_read_only_drive_offline_access_and_pkce`, `a_callback_is_accepted_only_from_the_session_and_browser_that_began_it`, web `GoogleDriveImportPage.test.ts` (the callback notice and "Connected as"); `01_identity/src/drive.rs`, `11_http_api/src/registry/signin/google_drive.rs`, `pages/import/ConnectionCard.svelte` | epic outcome 1 |
| S2 | No Google client on the server: the page says the import is not turned on | covered | AZ-4726 check 1; `google_drive.rs::with_no_client_configured_every_operation_is_feature_off`, page test "says the import is off…"; `view.ts` `pageState`, the 404 `feature_off` of 11 | AZ-4726 outcome 1 |
| S3 | Choose the whole Drive | covered | AZ-4723 AC-1; `03_transfer/tests/transfer/drive_import.rs::a_run_is_planned_and_copied_to_the_end_with_exports_and_skips`, page test (the start body); `import/drive/listing.rs`, `ChooseCard.svelte` | epic outcome 2 |
| S4 | Choose chosen folders (and a chosen folder Google no longer has) | gap-unclear | question G1 below | epic outcome 2; batch 283 discoveries 1, 4 |
| S5 | Files shared with the person: off by default | covered | AZ-4726 outcome 2; `11_http_api/src/registry/imports.rs:143` (`unwrap_or(false)`), page test (start body `include_shared: false`); `ChooseCard.svelte` | epic outcome 2 |
| S6 | The target folder, default "Google Drive" | covered | AZ-4726 outcome 2; page test (start body `target: 'Google Drive'`); `ChooseCard.svelte`, `registry/imports.rs` (start body) | epic outcome 2 |
| S7 | Docs, Sheets and Slides arrive as Word, Excel and PowerPoint | covered | AZ-4723 AC-1 (the export format of each Google type); `import/drive/plan_tests.rs`, `listing_tests.rs`, `drive_import.rs::a_run_is_planned_and_copied_to_the_end_with_exports_and_skips`; `listing.rs`, `copying.rs` | epic outcome 2 |
| S8 | The space check: "This needs 398 GB. You have 1.2 TB free." | covered | AZ-4723 AC-2; `plan_tests.rs::the_space_check_refuses_a_plan_larger_than_the_free_space`, `…accepts_a_plan_that_fits…`, `drive_import.rs::a_drive_larger_than_the_free_space_fails_before_any_copy`, `view.test.ts` (`spaceText`), the page's frame test; shown once planned, seconds after Start (decision D4, D18; batch 283 review F6) | epic outcome 2 |
| S9 | The copy runs on the server; the browser can be closed | covered | AZ-4723 outcome; the job on 12's scheduler (`import/drive/job.rs`), every `drive_import.rs` test runs without a browser; the cards say so | epic outcome 3 |
| S10 | A progress card: files and bytes of the total and the time left, over the realtime channel | covered | AZ-4725 AC-1, AZ-4726 check 2; `progress_tests.rs`, `11_http_api/src/realtime/drive_frames/tests.rs`, `tests/it/realtime/drive_import.rs`, page test "follows each pushed frame, and asks the server nothing more"; `progress.rs`, `drive_frames.rs`, `ProgressCard.svelte` | epic outcome 3 |
| S11 | Pause, Resume, Cancel | covered | AZ-4723 AC-3; `plan_tests.rs::pause_resume_and_cancel_move_the_run_between_its_states`, `drive_import.rs::pause_resume_and_cancel_move_the_run_and_any_other_pair_is_a_conflict`, `google_drive_runs.rs::pause_resume_cancel_and_the_sync_switches_reach_the_port_and_answer_the_run`, page tests (paused actions, resume); `service.rs`, `ProgressCard.svelte` | epic outcome 3 |
| S12 | Files appear as they land | covered | AZ-4723 outcome; each file is committed alone by the folder import's `write::import_file` (`copying.rs:174`) through 02's tree commit, which feeds the change feed the Files page follows; `drive_import.rs::a_run_is_planned_and_copied_to_the_end_with_exports_and_skips` | epic outcome 3 |
| S13 | A Skipped list with a reason each | covered | AZ-4723 AC-1, AZ-4725 AC-1; `plan_tests.rs::skipped_drive_entries_carry_their_reason_into_the_plan`, `drive_frames/tests.rs`, page test (done, the list and its reasons); `SkippedList.svelte`, `run_repo.rs::view_of` (D18) | epic outcome 3 |
| S14 | The finish message "Google Drive import finished: N files, X. M skipped (see list)." | covered | AZ-4726 outcome 4; `view.test.ts` (`finishText`), page test (done); `view.ts`, `DoneCard.svelte` | epic outcome 4 |
| S15 | Keep in sync on by default; new and changed files appear within about a minute | covered | AZ-4724 AC-1; `sync_tests.rs::a_new_file_inside_is_copied_into_its_folder`, `…a_changed_file_is_copied_again…`, `drive_sync.rs::a_syncing_run_reads_the_change_list_once_its_interval_has_passed_and_blocks_a_second_start`, page test (the switch); `google_drive_sync_interval` 1 m (`shared/config/src/table.rs:190`), start body `keep_in_sync` default true, `syncing.rs` | epic outcome 4 |
| S16 | A file deleted in Drive is not deleted here | covered | AZ-4724 AC-1 ("deleted (kept)"); `sync_tests.rs::a_deleted_or_trashed_file_stays_here`, `drive_sync.rs::a_sync_copies_new_and_changed_files_and_keeps_the_trashed_ones`; `sync.rs` | epic outcome 4 |
| S17 | Disconnect stops it and revokes the access at Google; copied files stay; the page asks first | covered | AZ-4722 AC-3, AZ-4726 check 3; `google_drive.rs::disconnect_deletes_the_token_and_revokes_it_once`, `a_failed_revoke_still_deletes_the_token_and_logs_a_warning`, `drive_import.rs::a_disconnect_ends_the_run_disconnected`, page test (cancel sends nothing, confirm deletes once); `drive.rs` `disconnect`, `ConnectionCard.svelte` | epic outcome 4 |
| S18 | "Reconnect needed" shows a Reconnect button | covered | AZ-4722 AC-4, AZ-4726 outcome 5; `google_drive.rs::invalid_grant_marks_the_connection_reconnect_needed`, `view.test.ts`, page test (Reconnect); `drive.rs`, `view.ts` | AZ-4726 outcome 5 |
| S19 | One-way: nothing is ever written to Google Drive; read-only scope | covered | AZ-4722 AC-1 (read-only scope); `the_consent_url_asks_for_read_only_drive_offline_access_and_pkce`; the Drive client sends GET requests only (`import/drive/google.rs`, `changes.rs`: no POST, PUT, PATCH or DELETE) | epic constraint |
| S20 | Never into a vault | covered | the folder import's check, which the Drive plan extends (AZ-4723 constraint); `import/plan_tests.rs::a_target_in_a_vault_or_on_a_file_is_refused`, `a_vault_folder_below_the_target_is_skipped_with_everything_in_it`; `job.rs:288` maps it to `target_in_vault`, `view.ts` `failureText` | epic constraint |
| S21 | The page never asks the server on a timer | covered | AZ-4726 check 2; page test with every timer function faked and 10 minutes passed; `GoogleDriveImportPage.svelte` reads REST at open and when the socket becomes live | epic constraint |
| S22 | The token is sealed at rest, never in a response or log, deleted at disconnect | covered | AZ-4722 AC-2, AC-3; `google_drive.rs::the_refresh_token_is_sealed_at_rest_and_never_logged_or_returned`, `the_stored_token_is_sealed_under_the_master_key_for_its_own_account`; `drive_repo.rs`, 04's `SecretSealer` | epic constraint |
| S23 | Public use: Google's review and security assessment, or stay under 100 people | out-of-scope | epic `## Needs`: "Decision before public use: go through Google's review and security assessment, or stay under 100 people."; the path is in `_docs/04_deploy/google_drive_import_setup.md` §Later: more than 100 people | epic needs |
| G2 | An erased account's grant at Google | gap-unclear | question G2 below | batch 278 discovery 7 |
| G3 | Connect, reconnect and disconnect in the audit log | gap-unclear | question G3 below | batch 278 discovery 7 |
| B276 | Batch 276 discoveries 1-4 (ports first, wiring in 12, the job sees a disconnect, a retired master key) | covered | each row's handling and tests in `batch_276_loop10_report.md` | batch 276 |
| B278 | Batch 278 discoveries 1-6 (half-configured client, declined consent, token rotation, reconnect, unopenable token, token lifetime) | covered | `batch_278_loop10_report.md`; `01_identity/tests/google_drive.rs` | batch 278 |
| B279 | Batch 279 discoveries 1-5 (session expired at the callback, the callback's errors, feature off, release install, the new code) | covered | `batch_279_loop10_report.md`; `11_http_api/tests/it/identity/google_drive.rs` | batch 279 |
| B280 | Batch 280 discoveries 1-8 (long listing, restart mid-commit, refused listing, refused file, disconnect, edits here, erase, no run yet) | covered | `batch_280_loop10_report.md`; `drive_import.rs` | batch 280 |
| B281 | Batch 281 discoveries 1-8 (changes during the first copy, moved folders, the person's own moves and deletes, Google busy, out-of-scope types, a second start) | covered | `batch_281_loop10_report.md`; `drive_sync.rs`, `sync_tests.rs` | batch 281 |
| B282 | Batch 282 discoveries 1-8 (the skipped read, a lagging socket, the pace, a cycle's end, a large file, reconnect needed, the finish message, the broadcast) | covered | `batch_282_loop10_report.md`; `progress_tests.rs`, `drive_progress.rs` | batch 282 |
| B283 | Batch 283 discoveries 2, 3, 5, 6, 7 (the REST skipped list and frame free space, the space check after Start, a late REST answer, no Settings section, a run started elsewhere) | covered | `batch_283_loop10_report.md`; page and view tests | batch 283 |

Batch 283 discovery 8 (the web legs not run on this Mac) is a verification gap, not a usage angle: Run Tests owns it.

### Gaps that need a decision (gap-unclear)

#### G1: How a person picks Drive folders

**What is not decided**
The epic offers "the whole Drive or chosen folders". The page can only offer the whole Drive: the server has no route
that lists a person's Drive folders, and the browser never holds the Google token. A chosen folder that Google no
longer has is today dropped from the plan without a word. This is decision D17, asked as `OPERATOR_TODO.md` D58.

**Options**: in D17 (`_docs/02_task_plans/google-drive-import/decisions.md`): A, a route that lists one folder's
subfolders plus a picker like the move dialog (a task of its own, about 1-2 days); B, whole Drive only; C, paste
folder links.

**Recommendation**: A, as in D17; an independent check reached the same.

#### G2: An erased account's grant at Google

**What is not decided**
Disconnect deletes the token and asks Google to revoke the grant. Erasing an account deletes the token with the
account's other rows (`01_identity/src/account_repo.rs:66`) and asks Google nothing, so the person's Google account
still lists sunnycloud's access until they remove it there. The server can no longer use it: the token is gone.
Nothing in the specs says which an erase should do. Older database copies keep the sealed token
(`data_model.md:389`), so an unrevoked grant stays usable by whoever holds a copy and the keys. Card: decisions.md D19.

**Options**
- **A — revoke during the erase**: the purger asks Google to revoke, outside its transaction, as Disconnect does; a
  failure is logged. Trade-off: about 70 lines and one outbound call per erased account with a connection.
- **B — leave it**: the token is deleted here; the person removes sunnycloud in their Google account. Trade-off: no
  code; a manual step the person may not know about, and old copies keep a working token.

**Recommendation**: A — nothing manual and no working token left; an independent check reached the same.

#### G3: Drive connections in the audit log

**What is not decided**
Identity writes security events to the audit log (account created, provider linked, signed in, device approved,
sessions revoked; `01_identity/src/audit_events.rs`). Connecting Google Drive grants the server read access to the
person's whole Drive, and connecting, reconnecting and disconnecting write no event. Nothing in the specs says
whether they should. Card: decisions.md D20.

**Options**
- **A — two audit events**: "connected" and "disconnected", written like "provider linked", ids only. Trade-off: a
  small change in 01; one insert per connect or disconnect.
- **B — no audit**: the log lines stay the only record, without the acting session.

**Recommendation**: A — the existing pattern for binding an outside account; an independent check reached the same.

**Answers (owner, 2026-12-20)**: G1 A (a folder picker), G2 A (revoke at erase), G3 A (two audit events). Next:
`new-task --clarify` writes the two specs (the folder picker; revoke at erase plus audit events), then implement and
round 2.

### Gaps that are clear (gap-clear)

none

### Not walked

- An admin reset (`operator_identity_ops.md:42`, admins only) revokes sessions, device tokens and identities but
  leaves a Drive connection in place, so a Drive someone else connected keeps syncing in; raised by the second opinion
  of D20; the D19 task can take it if the owner wants.
- An account deactivated or out of quota in the middle of a run: mapped to `account_not_active` / `quota_exceeded`
  (`job.rs:283-287`) and shown by `failureText`, without a Drive-specific test.
- The 101st person who tries to connect while the app is unverified at Google (Google refuses the consent; the page
  shows the `access_denied` notice).

### Harness gaps

- `scenarios.md` absent (pre-4.7 spec): the epic has no scenario table, so no rows were appended; the baseline is the
  epic's queue item.

## Round 2

**Date**: 2026-12-20
**Implement pass**: batch 284 (AZ-4731, AZ-4732), `_docs/03_implementation/batch_284_loop10_report.md`; the loop's
`implementation_report_google-drive-import_loop10.md`
**Verdict**: COMPLETE — 6 covered / 1 out-of-scope / 0 gap-clear / 0 gap-unclear

Rows of round 1 that were `covered` or `out-of-scope` are unchanged by batch 284 and not walked again.

### Coverage matrix

| id | scenario | status | evidence | source |
|----|----------|--------|----------|--------|
| S4 | Choose chosen folders, and a chosen folder Google no longer has | covered | AZ-4731 checks 1-4; `import/drive/folders.rs` (`the_subfolders_are_the_folders_only_sorted_by_name`, `only_letters_digits_dash_and_underscore_make_a_drive_id`), `listing_tests.rs::a_chosen_folder_the_drive_no_longer_has_is_a_skipped_entry_with_its_reason`, `plan_tests.rs::a_missing_chosen_folder_is_skipped_and_the_others_are_planned`, `listing_tests.rs::chosen_folders_become_folders_of_the_target_and_a_nested_choice_comes_with_its_parent`, `drive_import.rs::the_picker_lists_a_folder_s_subfolders_and_refuses_a_malformed_parent_without_asking_google`, `google_drive_folders.rs`, `picker.test.ts`; `service.rs` `folders`, `google.rs` `child_folders`, `registry/imports.rs` `GET /imports/google-drive/folders`, `FolderPicker.svelte`, `ChooseCard.svelte` | round 1 G1, D17 A |
| G2 | An erased account's grant at Google is revoked | covered | AZ-4732 checks 1, 2; `google_drive_erase.rs::an_erased_account_s_connection_is_deleted_and_revoked_once`, `a_live_account_s_connection_is_left_alone`, `a_failed_revoke_at_erase_still_deletes_and_logs_a_warning`, `purger/drive_grant.rs` (both tests); `drive.rs` `revoke_for_erase`, `drive_repo.rs` `delete_if_deleting`, `deletion_purger.rs` `revoke_drive_grant`, `server/src/root/lists.rs` | round 1 G2, D19 A |
| G3 | Connect and disconnect in the audit log | covered | AZ-4732 check 3; `google_drive_erase.rs::connect_and_disconnect_each_write_one_event_with_ids_only`, `a_failing_audit_insert_fails_the_connect_and_the_disconnect`; `audit_events.rs` builders, `drive_repo.rs` `record_in` | round 1 G3, D20 A |
| R2-1 | A reconnect (a renewed connection) is audited too | covered | AZ-4732 outcome 2 ("a new or renewed connection"); every connect goes through `store` → `drive_repo::upsert` with the event; `connect_and_disconnect_each_write_one_event_with_ids_only` | axis: new event, existing caller |
| R2-2 | A start with a folder id Drive could not have made | covered | AZ-4731 constraint (ids are Drive ids) and batch 284 review nit 1; `drive_import.rs::a_start_with_a_folder_id_drive_could_not_have_made_is_refused_and_no_run_exists`; `service.rs` `start` | batch 284 review |
| B284 | Batch 284 discoveries 1-5 (no "has subfolders", the missing folder's label, a refusal shown as not found, a failed revoke at erase, the tree test config) | covered | `batch_284_loop10_report.md` and the tests above; row 1 is recorded in the AZ-4731 spec's `## Result` | batch 284 |
| R1-NW1 | An admin reset leaves a Drive connection in place | out-of-scope | AZ-4732 `## Excluded`: "An admin reset leaving a Drive connection in place (raised by the D20 second opinion): a separate decision, not this task." | round 1 Not walked |

### Gaps that need a decision (gap-unclear)

none

### Gaps that are clear (gap-clear)

none

### Not walked

- Round 1's other two rows stay not walked: an account deactivated or out of quota mid-run (mapped and shown, no
  Drive-specific test), and the 101st person while the app is unverified at Google.

### Harness gaps

- `scenarios.md` still absent (pre-4.7 spec): no rows appended.

