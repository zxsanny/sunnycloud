# Batch 140, loop 1: AZ-3772, AZ-3847, AZ-3815 (AZ-3799 blocked)

**Batch**: 140
**Tasks**: AZ-3772_quota_security_perf_acceptance, AZ-3847_media_integration_suite, AZ-3815_cli_acceptance_perf_security; AZ-3799_s1_caddy_h2_spike blocked
**Date**: 2026-11-28
**Tracker**: AZ-3772, AZ-3847, AZ-3815 → In Testing after the commit (read back); AZ-3799 back to To Do with a comment (need N1)
**Last cumulative review**: batches 137-139 (the next is due with batch 142)

Built by three parallel workers with disjoint owned paths and their own cargo target folders (`subagents.md`), then
a fourth for the e2e-ctl additions; the parent applied the shared-file changes, the decision and the review fixes.

## Task Results

| Task | Status | Files | Tests | Issues |
|------|--------|-------|-------|--------|
| AZ-3772 | Done | 07a tests (4 new), `ledger_repo.rs` fix, `suites/quota/` | 07a crate 69 passed, 1 NOT-RUN(HW-REF); AT-07a-1, AT-07a-2 pass on core | PT-07a-1 targets inconsistent (leftover row) |
| AZ-3847 | Done | `08_media_jobs/tests/media/accept_faults.rs` (new), `effect_plan.rs`, `critical-paths.txt`, 08 tests.md | `media-api` 128 + 30 + 1 passed; IT-08-17 real probes 1 passed; AC-5 gate OK | none |
| AZ-3815 | Done | `suites/operator_cli/` (PT-12-1, PT-12-2, `perfdata.py`, `conftest.py`), `scheduler_overhead.rs`, `janitor_grid.rs` (new), janitor `engine.rs` (D3) | PT-12-1, PT-12-2 pass on core; server crate janitor tests green | PT-12-2 idle statements 4 (target 3) |
| AZ-3799 | Blocked | none | none | needs N1: a 1 GbE link at 20 ms RTT (`OPERATOR_TODO.md`) |

## What was built

- **AZ-3772**: ST-07a-1..3 and PT-07a-1 at the ledger boundary on real PostgreSQL 18 (`security_scoping.rs`,
  `security_inputs.rs`, `security_roles.rs`, `perf_hot_row.rs`; the REF-SRV timing case is `NOT-RUN(HW-REF)`), and
  AT-07a-1, AT-07a-2 on the core stack. Product fix: `reserve` overflowed `bigint` once a limit dropped under an
  extreme usage (raw SQLSTATE 22003); the RESERVE fit check is now in `numeric`, as 07a's description specifies
  (`used + reserved + n <= limit`), same result for every in-range value, still one atomic UPDATE.
- **AZ-3847**: most of it had shipped in batch 127; AC-5 (coverage) was the open part. Three streaming faults
  (lease ends mid-body, body breaks part-way, stored input file gone) and IT-08-1's `supported_kinds_for` check;
  `critical-paths.txt` now gates `derived_store.rs` and `job_repo.rs` at 90% and the 08 crate at 75%, measured on
  merged lcov as the CI coverage job does (the old leftover's JSON-summary premise was out of date and is removed).
  08 tests.md no longer calls IT-08-19 blocked.
- **AZ-3815**: AT-12-1/2 and ST-12-1..4 had shipped in batch 124; PT-12-1 and PT-12-2 were placeholders. Now:
  DS-29 and DS-11 generators (`perfdata.py`), PT-12-1 on the stack, PT-12-2 on the stack (CPU, janitor cycles at
  production intervals) and in the composition root (`scheduler_overhead.rs`: statements, cycle p95, connections).
  Product change (decision D3, option A, operator 2026-11-28): the janitor scheduler gives each janitor a fixed
  start offset and a fixed schedule (no drift, overrun-then-skip); no janitor waits for another.
- **Harness**: e2e-ctl `exec-operator` `elapsed_ms`/`stdout_lines`, `inspect {"usage": "api"}` (cgroup v2),
  `api-variant` (`tests/api-variants/production-intervals.yml`), `quota-drift`, `inspect settings` reports the
  session cap and preallocation; the stub self-test counts 28 actions.

## Code Review Verdict

PASS_WITH_WARNINGS: `reviews/batch_140_loop1_review.md`. No Critical or High. Fixed: leftover row for PT-07a-1, the
variant fixture's teardown on a failed setup, the REF-SRV quota case gating on failure thresholds only, the scheduler
test's lower-bound note. Accepted with reasons: the two `record_measured` shapes (a shared perf kit is a follow-up),
and five Low items.

## Test Suite

- Core stack, full (`tests/run.sh --profile core`): 135 passed, 0 failed, 9 NOT-RUN with a code; 66 skips are the
  worker suite, which runs on H2 only. New: PT-12-1 pass (500 accounts, 100,000 files: `serve` ready 1.1 s, user
  list 0.13 s, `doctor` 4.4 s, api memory peak 18 MiB), PT-12-2 pass (api CPU 0.82% over 10 idle minutes, every
  janitor on its interval), AT-07a-1 pass (this host has the room; no C-LARGE skip), AT-07a-2 pass. The fixture's
  `try`/`finally` (review fix 3) came after the stack's image was built: it changes only the failure path.
- In the composition root: PT-12-2 1 scheduler connection in use (limit 2), 4 statements per idle cycle (target 3,
  fail above 10), cycle p95 1.0 ms.
- CI-parity: PASS. `scripts/ci/rust-lint.sh` all 9 steps (fmt, six clippy passes `-D warnings`, offline query data);
  whole workspace `cargo llvm-cov nextest`: 4,417 tests, 4,416 passed, 1 failed under load
  (`decoder-runner::image_bounds a_900_megapixel_header_is_refused_in_under_two_seconds_below_200_mib`, 2.39 s with
  48 test threads at load 15; alone 0.73 s, pass; decoder untouched); the vault, test-clock and http-api test-clock
  steps green; merged-lcov coverage gate OK (93.05% overall; every critical path at or above its floor). e2e-ctl host
  tests 112 OK; consumer unit selftests 55 passed.
- Environment for this run: the dev database `sunnycloud-pg18` recreated after the Docker repair (`scripts/ci/README.md`);
  `pg_dump`/`pg_restore`/`psql` wrappers into that container (scratchpad only) because the host has no PostgreSQL 18
  client.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | At production intervals 8 janitors fell due together and held 8 connections; AC-4 allows 2. | AZ-3815 AC-4 | Decision D3 (card `_docs/02_task_plans/az-3815-cli-perf/decisions.md`): option A, built. | clear (decided) |
| 2 | `reserve` overflowed `bigint` after a limit dropped under an extreme usage. | AZ-3772 AC-2 | Fixed in `ledger_repo.rs` with two proving cases. | clear |
| 3 | A worker body that breaks part-way surfaces as `WorkerJobError::Storage` (a server-side failure): nothing kept, retry works, but it may log at error level or trip storage alerts when a worker disconnects. | IT-08-10/11; `worker_job_protocol.md` | Owner: should a broken worker body get its own non-storage code? The test pins today's behaviour. | unclear |
| 4 | PT-07a-1's targets contradict each other: with 64 transactions in flight on one row, a 30 ms p95 needs about 2,133 tx/s, above the 500 tx/s target. | AZ-3772 AC-4 | Recalibrate on REF-SRV (leftover row). | unclear |
| 5 | AT-07a-1 needs about 210 GiB free for the blob volume (50 GiB starts preallocate). | AZ-3772 AC-5 | Reports NOT-RUN(C-LARGE) when short; ran here. Owner may prefer a variant with `SUNNYCLOUD_BLOB_PREALLOCATE=false`. | unclear |
| 6 | The DS-29 and DS-11 generators did not exist; built suite-local through the product's routes. | test-data.md | Move to `tests/tools` when the desktop suites need them. | clear |
| 7 | `exec-operator` keeps the last 4,096 characters; JSON parsing of a larger `doctor --json` would break. | AZ-3815 AC-3 | Watch when findings grow. | clear |
| 8 | DS-03 and DS-07 are not in the harness yet. | AZ-3772 AC-6 | Stand-ins documented in the case module. | clear |
| 9 | Database host CPU is not sampled by the Rust harness. | AZ-3772 NFR | The perf runner's host sampler on REF-SRV. | unclear |

## Next

The next ready tasks in `todo/`; AZ-3799 when need N1 is met.
