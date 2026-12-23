# Code Review Report
**Batch**: 280 (AZ-4723) | **Date**: 2026-12-20 | **Verdict**: PASS_WITH_WARNINGS

Scope: `src/components/03_transfer/src/import/drive/` (new: `mod.rs`, `google.rs`, `listing.rs`, `plan.rs`,
`planning.rs`, `copying.rs`, `job.rs`, `service.rs`, `run_repo.rs`, `file_repo.rs` and the unit tests),
`import/{mod.rs, plan.rs}`, `janitor_repo.rs` (the run claim), `lifecycle.rs` (the erase), `config.rs`, `lib.rs`,
`Cargo.toml`; migration `20261220110000_create_transfer_google_drive_runs`; `contracts/src/transfer/google_drive.rs`
(`ListingRefused`); `shared/error/src/code.rs`, `sync-core/src/wire_table.rs`, `shared/config/src/table.rs`;
`11_http_api/src/{registry/imports.rs (new), registry/mod.rs, services.rs, port_error/files.rs}`;
`server/src/root/{domain.rs, api.rs, lists.rs}`; tests in 03 (`drive_import.rs`, `drive_support.rs`), 11
(`identity/google_drive_runs.rs`, the harness, the error and matrix tables) and the server (`composition_scheduling`);
the OpenAPI snapshot and the web client; contracts `google_drive_import.md` 1.1.0, `api_v1_surface.md` 1.25.0,
`sc_error.md` 1.5.0, `problem_details.md`; `data_model.md`, 03's description, `01_helper_config.md`.

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| F1 | High | Bug | src/components/03_transfer/src/import/drive/planning.rs (`list`) | A listing Google refuses left the run in `planning`, listing the whole Drive again every cycle |
| F2 | Medium | Bug | src/components/03_transfer/src/import/drive/copying.rs (`copy`) | A cancel committed while the last file finished could be overwritten with `done` |
| F3 | Low | Spec-Gap | AZ-4723 outcome ("not enough space refuses the start") | The space check ends the run before any copy instead of refusing the start |

### Finding Details
**F1: A refused listing never ended the run** (High / Bug), fixed in this batch
- A 403 that is not a rate limit, a 400 (an expired page token) or an answer the server does not read was a fault:
  the run stayed `planning` and each 10 s cycle listed the Drive again up to the failing page, without end.
- Fix: `listing_stop` ends the run `failed: listing_refused` (new `DriveRunFailure::ListingRefused`, contract rule 7,
  the migration's check, 03's and 11's mappings, the OpenAPI enum); Google busy (429, 5xx, no answer) still waits.
  Test: `a_listing_google_refuses_ends_the_run_instead_of_listing_again_every_cycle`. Decision D9.

**F2: A cancel overwritten with done** (Medium / Bug), fixed in this batch
- The copy loop read the run's state without a lock and then set `done` with an unguarded update; a pause or a cancel
  committed between the two was lost. The read now takes the row lock `act` takes.

**F3: The space check runs after the start** (Low / Spec-Gap), accepted
- Listing a large Drive takes minutes, longer than a request may wait, so `POST` answers 201 at once and the job ends
  the run `failed: no_space` with both numbers before any file is copied or any folder created. Nothing is copied, as
  the spec asks; the person sees the numbers a few seconds after the button instead of on it. Decision D4.

## Phases
1. Context: AZ-4723 outcome (choices, the plan from a Drive listing, the space check, one background job per person
   that survives a restart, pause, resume, cancel; three routes), AC 1-3, the contract `google_drive_import.md`.
2. Spec compliance: AC 1 `plan_tests.rs` and `listing_tests.rs` (new, changed by `md5Checksum` or time and size,
   already there, skipped with its reason, the export of each Google type); AC 2
   `the_space_check_refuses_a_plan_larger_than_the_free_space`, `…accepts_a_plan_that_fits…`; AC 3
   `pause_resume_and_cancel_move_the_run_between_its_states`, `a_commit_that_landed_before_a_restart_is_recognised…`.
   Against PostgreSQL: 9 integration tests (a whole run, a second run copying only the changed file, pause, resume,
   cancel, restart, no space, disconnect, refused listing, the erase). One write path: each file goes through the
   folder import's `import_file`; the plan reuses its `plan_with` and `prepare`. Nothing writes to Google: the client
   only sends GET with the read-only scope's token.
3. Quality: every file under 500 lines (the job split into job, planning and copying; the runs table into run_repo and
   file_repo); SQL only in `*_repo.rs`; no `now()` in SQL; timestamps bound as micros.
4. Security: the routes are `SessionOnly` (device token 403), the two writes in the CSRF matrix; every statement runs
   in the account's scope under RLS except the claim, which is system scope, returns ids only and is on the
   `run_system` allowlist; the three tables carry `account_id` with the tenant policy; the token stays in 01 and is
   held in memory for one claim; the Google client is HTTPS only, no redirect, no proxy, the platform verifier, the
   file id one encoded path segment, bodies capped (exports 11 MiB, JSON 8 MiB). Choices are bounded (1,000 folders of
   at most 256 bytes, a target of 4,096 bytes) in the route and in the table. The chosen folder ids never reach
   Google's query: the whole Drive is listed and the folders picked in the server.
5. Performance: one claim per cycle per run, renewed every third of the lease; the plan stored in chunks of 1,000;
   exports in memory under 11 MiB, binary files streamed. A listing holds the Drive's metadata in memory once per
   planning (about 1 KB a file).
6. Cross-task: two new 409 codes (`import_state_conflict`, `reconnect_needed`) reach the sync client's table and the
   web client; AZ-4725 adds the live frames on top of `current`; AZ-4726's page shows `failure` and the numbers.
7. Architecture: 03 owns the import (contract `google_drive_import.md`); 11 calls only `DriveImportService`; 01 is
   reached only through `DriveAccess`; 12 builds `PgFolderImport` once and shares it, and schedules the job with the
   other janitors on `google_drive_import_interval`.
