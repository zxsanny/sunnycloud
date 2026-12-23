# Code Review Report
**Batch**: 281 (AZ-4724) | **Date**: 2026-12-20 | **Verdict**: PASS_WITH_WARNINGS

Scope: `src/components/03_transfer/src/import/drive/` (new: `changes.rs`, `sync.rs`, `sync_tests.rs`, `sync_repo.rs`,
`syncing.rs`; changed: `google.rs`, `listing.rs`, `plan.rs`, `planning.rs`, `copying.rs`, `job.rs`, `service.rs`,
`run_repo.rs`, `file_repo.rs`, `mod.rs` and the unit tests), `import/mod.rs` (`prepare_ids`), `janitor_repo.rs` (the
claim of a due syncing run), `config.rs`, `lib.rs`; migration `20261220130000_google_drive_import_keep_in_sync`;
`contracts/src/transfer/google_drive.rs` (`923ab826`); `shared/config/src/table.rs`; `11_http_api/src/registry/imports.rs`;
tests in 03 (`drive_sync.rs` new, `drive_support.rs`, `drive_import.rs`, the config fixtures) and 11
(`identity/google_drive_runs.rs`, the harness, the matrix samples); the OpenAPI snapshot and the web client; contracts
`google_drive_import.md` 1.2.0, `api_v1_surface.md` 1.26.0; `data_model.md`, 03's description, `01_helper_config.md`,
decisions D10-D13.

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| F1 | Medium | Bug | src/components/03_transfer/src/import/drive/syncing.rs (`sync`) | Google busy during a sync asked Google again every 10 s cycle |
| F2 | Medium | Bug | src/components/03_transfer/src/import/drive/syncing.rs (`rows`) | A new file in a folder the person deleted here was queued into the deleted folder |
| F3 | Low | Bug | src/components/03_transfer/src/import/drive/syncing.rs (`rows`) | Two new Drive files of one name in one folder were both queued for the same place |
| F4 | Low | Performance | src/components/03_transfer/src/import/drive/syncing.rs (`try_sync`) | Every sync read loaded all of the account's copy records, even with no change |
| F5 | Low | Spec-Gap | AZ-4724 outcome ("each change becomes the next step") | A re-plan brings back what the person deleted here, as a new run would |
| F6 | Low | Performance | src/components/03_transfer/src/import/drive/syncing.rs (`read_changes`) | The whole change list since the token is held in memory before the steps |

### Finding Details
**F1: Google busy re-read every cycle** (Medium / Bug), fixed in this batch
- A 429 or 5xx on `changes.list` returned `Stop::Later`, which leaves `sync_due_at` in the past: the next 10 s cycle
  claimed the run and asked the busy Google again.
- Fix: `sync` sets `sync_due_at` one interval ahead on `Stop::Later` (`run_repo::sync_later`, the token unchanged).
  Test: `google_busy_during_a_sync_waits_the_interval_rather_than_the_next_cycle`.

**F2: A deleted folder filled again** (Medium / Bug), fixed in this batch
- The folder map keeps the node of each Drive folder; when the person deleted that folder here, a new file in Drive
  was still queued with the deleted folder as its parent (the copy then failed or wrote into a tombstone).
- Fix: `rows` checks that the folder here is live (once per folder per read) and leaves the file out otherwise:
  deletions here are the person's. A new Drive folder under a deleted one already maps to `TreeChanged`, which the
  sync ignores. Test: `a_new_file_in_a_folder_the_person_deleted_here_is_not_copied_and_the_run_keeps_syncing`.

**F3: Same name twice in one read** (Low / Bug), fixed in this batch
- Drive allows two files of one name in a folder; a plan skips the second (`SameNameAs`), a sync did not.
- Fix: `rows` compares names as the tree does (`name_key`) per folder and skips the second as `SameNameAs`.
  Test: `two_new_files_of_one_name_in_one_folder_copy_the_first_and_skip_the_second`.

**F4: All copy records every minute** (Low / Performance), fixed in this batch
- A syncing run read the folder map and every `google_drive_copies` row of the account once a minute, though most
  reads bring no change. Now nothing is loaded when the list is empty, and only the copies of the changed ids
  (`file_repo::copies_of`, `drive_id = ANY($2)` on the primary key) otherwise.

**F5: A re-plan undoes deletions here** (Low / Spec-Gap), accepted
- A refused token or a folder new to the run plans the run again; the plan, like a new run, recreates a folder or a
  file the person deleted here when Drive still has it. The spec asks only that a re-plan copies nothing that is
  already here (AC-2), which holds: `a_change_token_google_refuses_plans_the_run_again_and_copies_only_what_changed`.
  Following deletions through a re-plan would need a record of what the person deleted; not built (D10).

**F6: The change list in memory** (Low / Performance), accepted
- `read_changes` gathers every page before the steps (about 200 bytes a change); the claim is renewed after each page.
  The common read is one page. The largest case is `sync_on` long after a sync was turned off: 100,000 changes are
  about 20 MB for one read, once. Paging the steps would split the token's progress from the moves; not worth it now.

## Phases
1. Context: AZ-4724 outcome (Keep in sync on by default; changes followed as steps; an expired token re-plans), AC 1-2,
   the contract `google_drive_import.md` 1.2.0 rules 8-9.
2. Spec compliance: AC-1 `sync_tests.rs` (14 tests: a new file, changed and unchanged, a Google doc by time and size,
   moved or renamed inside, moved in, moved out, deleted or trashed, the last change counts, a folder moved in and
   out, a chosen folder renamed and the Drive's root never, a new folder, a folder the plan skipped, shortcuts and
   forms left to a new run, the folder map) and `drive_sync.rs` (9 tests on PostgreSQL with the fake Google's change
   list); AC-2 `token_refused`'s unit test and
   `a_change_token_google_refuses_plans_the_run_again_and_copies_only_what_changed`. The sync switches:
   `keep_in_sync_off_ends_a_syncing_run_and_on_brings_a_done_one_back`, `keep_in_sync_off_stops_the_reads_…`, the
   routes test. One write path: files go through the stored plan and the folder import's `import_file`; folders
   through `PgFolderImport::folder`; moves through `TreeService::update_node`.
3. Quality: every file under 500 lines (`file_repo.rs` 485, `syncing.rs` 382); the steps are pure (`sync.rs`) and the
   I/O apart (`syncing.rs`); SQL only in `*_repo.rs`; no `now()` in SQL; timestamps bound as micros; the migration
   reverts (a syncing run becomes done).
4. Security: no new route; the action body gains two enum values, the start one boolean, both validated by the
   schema and the handler (`a_malformed_start_or_action_is_400…` adds `keep_in_sync: "yes"`). The change calls are
   GET with the read-only token, `pageToken` passed as a query value (encoded), the answer capped as the listing's
   (8 MiB JSON). The new table carries `account_id` with the tenant policy and is in the erase; the claim stays system
   scope returning ids only. A token Google refuses re-plans rather than looping.
5. Performance: a syncing run is read once per `google_drive_sync_interval` (1 min) under a partial index on
   `sync_due_at`; an empty change list costs one GET and one UPDATE (F4); Google busy waits the interval (F1).
6. Cross-task: AZ-4725 (live progress) will push the run's state, `syncing` included; AZ-4726 (the page) shows the
   switch and the state. The OpenAPI and the web client carry both.

## Verdict
PASS_WITH_WARNINGS: four findings fixed with tests in this batch; F5 and F6 (Low) accepted with their reasons.
