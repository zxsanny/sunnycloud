# Code Review Report
**Batch**: 282 (AZ-4725) | **Date**: 2026-12-20 | **Verdict**: PASS_WITH_WARNINGS

Scope: `contracts/src/transfer/google_drive.rs` (`4a431368`: `DriveImportProgress`, `DriveSkippedFile`,
`DriveImportNotifier`, `DriveImportSubscription`); 03 `src/import/drive/` (new `progress.rs`, `progress_tests.rs`;
changed `job.rs`, `copying.rs`, `service.rs`, `run_repo.rs` (`first_skipped`), `mod.rs`), `config.rs`; migration
`20261220150000_google_drive_import_progress` (a partial index); `shared/config/src/table.rs`
(`google_drive_progress_interval`); 05 `drive_progress.rs` (`InProcessDriveImportNotifier`); 11
`realtime/drive_frames.rs` (+ tests), `realtime/session.rs`, `realtime/mod.rs`, `registry/mod.rs`, `server.rs`; the
server's `root/domain.rs` and `serve/start.rs`; tests in 03 (`drive_progress.rs` new, `drive_support.rs`, the config
fixtures) and 11 (`it/realtime/drive_import.rs` new, the route-context fixtures); the shared vector file; the web
`realtime/` (`schemes.ts`, `frames.ts`, `client.svelte.ts`, `index.ts`, two new test files, `frames.test.ts`) and
`api/client.ts`; contracts `realtime.md` 0.6.1 and `google_drive_import.md` 1.3.0; `data_model.md`, the 03, 05 and
16 descriptions, `01_helper_config.md`, decisions D14-D16.

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| F1 | Low | Bug | src/components/03_transfer/src/import/drive/job.rs (`run_cycle`) | The last files of a copy cycle that ended at its budget were announced only in the next cycle |
| F2 | Low | Spec-Gap | AZ-4725 outcome ("about once a second while copying") | One very large file shows no movement until it is copied |
| F3 | Low | Maintainability | src/server/src/root/domain.rs | 498 lines, at the soft cap |

### Finding Details
**F1: The end of a copy cycle waited for the next cycle** (Low / Bug), fixed in this batch
- The job announced after a step only when the run's state changed. A copy that stopped at the cycle's budget
  (300 s) is still `running`, so the files copied since the last paced announcement (under a second's worth) reached
  the page only in the next cycle, about 10 s later.
- Fix: a step that copied files always announces at its end (`unless` is dropped when `handled > 0`), at most one
  extra announcement per cycle. Test: `the_last_files_of_a_copy_that_stops_at_the_cycles_end_are_announced_at_once`
  (the fake Google now takes a given time per download on the rig's clock).

**F2: A large file stands still** (Low / Spec-Gap), accepted
- The run's `bytes_done` moves when a file is committed, so a single file of several GB shows no movement while it
  copies; the pace is checked between files. The spec asks for "at most about once a second", which holds.
  Progress inside a file would need the copy to report bytes as it streams and a stored or in-memory count per run;
  not built. The page (AZ-4726) can show the file being copied if the owner asks.

**F3: `domain.rs` at the cap** (Low / Maintainability), accepted
- Registering the notifier took it from 491 to 498 lines. The next registration there should first move the import
  services (`GoogleDriveImport`, folder import) to a file of their own.

## Phases
1. Context: AZ-4725 outcome (a new frame with state, counts, time left and the skipped files; to the person's
   sessions only; at most about once a second while copying, at once on a state change) and AC 1-2; contracts
   `realtime.md` `DriveImport` 0x25 and `google_drive_import.md` rule 11.
2. Spec compliance: AC-1 `progress_tests.rs` (`an_announcement_carries_the_counts_the_time_left_and_the_skipped_files_for_the_owner`,
   `there_is_no_time_left_before_a_byte_is_copied_or_outside_the_copy`), 11 `drive_frames/tests.rs` (the bytes of
   the two vectors, every field unpacked, every state and failure number, only the own account's announcement becomes
   a frame) and the socket tests `a_socket_hears_its_accounts_import_from_hello_on_without_subscribing`,
   `another_accounts_import_is_not_pushed`. AC-2 `progress_is_announced_at_most_once_an_interval` and on PostgreSQL
   `while_a_run_copies_progress_is_announced_at_most_once_a_second_with_the_time_left`,
   `a_start_and_each_state_change_are_announced_with_the_counts_and_the_skipped_files`,
   `the_persons_pause_resume_and_cancel_are_announced_at_once`. The finish message is the page's (AZ-4726); the
   frame carries everything it needs.
3. Quality: one primitive, shaped like `ThumbNotifier` (D14); the pure parts (`Pace`, `time_left`, `progress_of`) apart
   from the read (`announce`); SQL only in `run_repo.rs`; the wait is a config key (`google_drive_progress_interval`,
   1 s) with its zero check; files under 500 lines (`session.rs` 442, `frames.ts` 432, `client.svelte.ts` 479, `domain.rs` 498, F3).
4. Security: a frame goes only to sockets whose principal is the run's account (`drive_import_frame` compares the
   account the announcement was read under, `Scope::Account`); no client frame, no new route; the skipped paths are
   the person's own file names. The web decoder refuses an unknown state or failure number and unequal lists, never
   throws.
5. Performance: while copying, one short account-scoped read per second per active run (the row and the first 100
   skipped rows under the new partial index); the broadcast keeps 64 announcements, a slow socket skips to the newest;
   a frame is about 100 bytes plus the skipped paths.
6. Cross-task: AZ-4726 (the page) follows the run with `followDriveImport` after its REST read, and reads again after a
   reconnect; the REST and frame names of state and failure are the same.

## Verdict
PASS_WITH_WARNINGS: F1 fixed with a test in this batch; F2 and F3 (Low) accepted with their reasons.
