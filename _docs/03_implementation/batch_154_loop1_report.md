# Batch 154, loop 1: AZ-4422, AZ-4423, AZ-4424, AZ-4425

**Batch**: 154
**Tasks**: AZ-4422_server_info_version_from_release, AZ-4423_production_refuses_plain_http_public_url, AZ-4424_worker_timer_config_ranges, AZ-4425_tree_error_edited_since_removed
**Date**: 2026-12-01
**Tracker**: AZ-4422 to AZ-4425 → In Testing after the commit (read back)
**Last cumulative review**: batches 149-151 (due now: batches 152-154)

Four backlog items taken as tasks (the todo tasks still need hardware this host does not have: OPERATOR_TODO N4, N5).
Three parallel workers with exclusive file lists; each built in its own target folder (deleted).

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4422 | Done | `build_info` 2 unit, `server_info_version` 3, http-api 112 unit + 417 `it` (the key list now 11), `serve_start` (served body carries `version`), consumer `suites/http_api/test_server_info_version.py` PASS against the stack image built with `VERSION: e2e` | the spec said server-info already had a `version`; it had none: field added (contract 1.3.0) |
| AZ-4423 | Done | identity `config_public_url` 3 new/replaced, one fails on the old rule | 3 server tests had to set `environment=development` beside `allow_plain_http_dev` |
| AZ-4424 | Done | `shared/config/tests/ranges.rs` 6 (5 fail on the old code), worker `config` 3, watchdog 3 (one panics on the old code) | enforcement is split (below) |
| AZ-4425 | Done | tree `errors` row removed; whole tree suite 173 PASS | none |

## What was built

- **AZ-4422**: `sunnycloud_server::build_info::VERSION` (the image's `VERSION` build argument, handed to the compiler as
  `SUNNYCLOUD_BUILD_VERSION` in the last `RUN` of the builder stage, after the dependency layers; the package version
  when unset). The CLI `version`, the `build_info` metric and `GET /api/v1/server-info` (`version`, new field) share it.
  Contract `server_info.md` 1.3.0 with the security note updated; OpenAPI snapshot and the generated TS schema regenerated.
- **AZ-4423**: `IdentityConfig` carries `environment`; `allow_plain_http_dev=on` with `environment=production` is
  `ForbiddenInRelease` naming the key, for `serve` and `doctor`. Acceptance doc corrected.
- **AZ-4424**: ranges for `decoder_silence_timeout`, `decoder_cancel_grace` (100ms to 1h), `photo_job_timeout`,
  `video_job_timeout` (1s to 7d); the worker refuses an out-of-range value in every environment
  (`WorkerError::TimerRange`); the watchdog adds durations with `checked_add`.
- **AZ-4425**: `TreeError::EditedSince` removed (the service error keeps `current_revision`).

## Code Review Verdict

`reviews/batch_154_loop1_review.md`: PASS_WITH_WARNINGS (2 Medium, 8 Low); R1, R3, R4, R6, R9 fixed.

## Decisions

None. The ceiling is enforced in two places for now; backlog `config-bind-ceilings-in-every-environment`.

## Test Suite

- Web unit: 1,059 PASS.
- Host problems met on the way: `/develop` filled to 100 % (the three worker target folders and the stack build cache);
  every Rust leg and the first core run died on "No space left on device" and were rerun after the folders were deleted.
  The host load average was 30-57 for long stretches (other projects), which made stack resets exceed their 180 s limit.
  Reruns are listed below.
- Server tests: `command_config` (the identity key group now lists `environment` as bound elsewhere), `doctor_findings`,
  `doctor_preflight` (set `environment=development` for the plain-http provider) fixed and PASS.
- Browser, profile `web`: 159 PASS, 0 FAIL (first run: a stack recreate hit its 180 s limit under load, 9 cases did not
  run; rerun clean).
- Core profile: first full run 1 FAIL and 35 setup errors, all from `db-restore` / `api-variant` stack resets timing out
  at 180 s under IO pressure (host load average 30-130, other sessions running `initdb` loops). Rerun of every suite
  that errored (operator_cli, quota, share_links, sign_in, media, edge): 78 PASS, 7 skipped, 3 errors that are the same
  `db-restore` timeout in a teardown or setup (the two tests that had run PASSED, including the 100,000-file latency
  test; the third, `sign_in/test_sign_in.py`, rerun alone: 3 PASS). The new `test_server_info_version.py` PASS in both runs.
- Test-clock leg and vault leg: only `migrate_interrupted` fails (commit `d073345`, outside this batch). Not green,
  outside this batch: `check-audit-sql.sh`, same commit.
- CI-parity: `rust-lint.sh` PASS, `test_hold` PASS, tree suite 173 PASS (alone, quiet machine).
- Coverage run: 4,569 tests; three runs each failed a different 1-4 load-sensitive tests (`publish_concurrency`,
  `race_move_edit`, `db_collector`, `lock`, `schema_state`, `writer_floor`, the decoder-runner stall test), every one PASS
  alone; so the 75 % / 90 % gate was not computed (same as batch 152).

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | `server-info` had no `version` field although the spec and `deployment_procedures.md` assumed it | AZ-4422 | Added as 1.3.0 in this batch | clear |
| 2 | Ceilings are enforced in the worker, in 01 identity and (production only) in `sc_config` | AZ-4424 | Backlog `config-bind-ceilings-in-every-environment` | clear |
| 3 | The host disk fills (`/develop` reached 100 %) when three worker target folders and image builds coexist | - | Worker folders are deleted at the end of each batch; gotcha written | clear |
| 4 | The docker image build with `--build-arg VERSION=1.2.3` itself was not run (the stack image, `VERSION: e2e`, was) | AZ-4422 | covered by the consumer test | clear |

## Commit

`[AZ-4422] [AZ-4423] [AZ-4424] [AZ-4425] Server-info version, production http refusal, worker timer ranges, tree error cleanup`. Body: `Loop: 1`.

## Next

Cumulative review of batches 152-154, then the next batch from the backlog.
