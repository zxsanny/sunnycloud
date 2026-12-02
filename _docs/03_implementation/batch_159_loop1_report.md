# Batch 159, loop 1: AZ-4449, AZ-4450, AZ-4451

**Batch**: 159
**Tasks**: AZ-4449_healthcheck_probes_configured_ops_address, AZ-4450_load_sensitive_tests_one_set, AZ-4451_pipeline_wiring_checks_by_behaviour
**Date**: 2026-12-02
**Tracker**: AZ-4449, 4450, 4451 → In Testing after the commit
**Last cumulative review**: batches 155-157 (the next, for 158-160, is due after batch 160)

Three parallel workers with exclusive file lists (server healthcheck; load-sensitive tests; pipeline wiring tests), plus two small fixes by the parent.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4449 | Done | `healthcheck` lib 11, `healthcheck_ops_addr` 4, `local_commands` 5, `command_config` 14, `command_tree` 5; clippy clean | default `127.0.0.1:9090` unchanged (no compose file sets `SUNNYCLOUD_OPS_ADDR`); the default port has only a unit test (9090 is taken on zxstation) |
| AZ-4450 | Done; one test left as it is | 17 tests passed 10 of 10 runs at load 15-20 and 10 of 10 beside a parallel workspace build at load 50-87; `publish_concurrency` 3 of 3 | `race_move_edit` keeps its 60 s limit (owner decision 2026-12-02); `image_bounds` and `probe_bounds` run alone (product bounds, AZ-3857 AC-2, AZ-3858 AC-1) |
| AZ-4451 | Done; 2 rows stay text checks | `pipeline_*` 11 files: all pass except `pipeline_db_restore` (5 need `pg_dump`: run with the wrapper by the parent) | `wiring_flows.rs` and the scrub writer-gauge rows: backlog `wiring-flows-by-behaviour` |

## What was built / found

- **AZ-4449**: `healthcheck` binds the `ops_addr` setting (the one `serve` binds) and probes it; a wildcard host is probed on loopback; the
  MVP scripts turn an empty or `0.0.0.0` host into `127.0.0.1` (`ops_readyz_url`); contract 1.5.0 and the gotcha updated.
- **AZ-4450**: causes found by reading, not guessing: `db_collector` took advisory lock 1552 where `sc_testdb` takes `0x5cdb_0001` around the
  same `ALTER ROLE` (this also explains `schema_state`: "tuple concurrently updated"); `lock` slept a fixed 700 ms; `interrupted` killed
  before the first statement committed (now waits for `wait_event = 'PgSleep'`); `publish_concurrency`, `hold_wake` and the decoder tests had
  limits of 2-5 s on a pool queue (now generous hang guards, same assertions); the sharing "uniform 404" compared the one-second `Date` header;
  `writer_floor` counts free bytes of the temp filesystem. **A production bug**: `decoder/src/proc_table.rs` failed the whole scan when any
  process on the host was exiting (`/proc/<pid>/stat` reads `X 0 -1 -1 ...`): fixed (`is_dead` skip, unit test); it is the likely cause of the
  `probe_facts` flake and of the old "OutputInvalid once" leftover.
- **AZ-4451**: the text-matching `CALLERS` tables of 11 pipeline test files are gone; 5 behaviour tests added (aborted upload, orphan sweep,
  receipt janitor, revision content and HEAD, folder create/rename feed stamps); no test lost; renaming bindings in `root/lists.rs`,
  `root/api.rs` and `root/domain.rs` breaks nothing, removing a registration still fails a test (shown in a scratch copy).

## Checks run (business-logic tests only, by the owner's direction of 2026-12-02)

Rust lint PASS; the touched crates (sc_db, sc_observability, decoder-runner, http-api, sync-feed, tree, blobstore) 1535 of 1536 passed, the one
failure (`probe_bounds`, a relative timing under load 100+) passes alone together with `image_bounds` (5 of 5, in the run-alone nextest group);
server vault leg and test-clock leg PASS (including `migrate_interrupted`). The `core` Docker profile was started and stopped at 52% (4 edge
tests failed at load 104 from other users' sessions; the edge suite re-run on a fresh stack passed 30, 2 skipped); coverage was not run: the
owner asked for business-logic tests only (memory `test-only-core-business-logic`), the infrastructure suites are not run for batches any more.

## Code Review Verdict

`reviews/batch_159_loop1_review.md`: PASS_WITH_WARNINGS (1 Medium: my 600 s hang guard for `race_move_edit`, reverted; 6 Low fixed or accepted).

## Decisions

Owner, 2026-12-02: keep the 60 s limit of `race_move_edit`; AZ-4445 closed without implementation (the key-group test keeps scanning source).
