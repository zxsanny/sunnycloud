# Code Review Report

**Batch**: 140, AZ-3772 (quota security/perf/acceptance), AZ-3847 (media integration suite, AC-5), AZ-3815 (CLI perf: PT-12-1, PT-12-2, decision D3), and the e2e-ctl additions they need | **Date**: 2026-11-28 | **Verdict**: PASS_WITH_WARNINGS (no Critical or High; four Low/Medium fixed, the rest accepted)

Evidence was gathered by a read-only agent that was given the specs and the diff, not this session's reading, and each
finding was checked here against the code. Earlier in the batch, two product defects were found by the workers' tests
and fixed with proving tests (not review findings): the RESERVE overflow in 07a (`ledger_repo.rs`, raw SQLSTATE 22003
instead of a typed refusal) and the janitor scheduler's 8 concurrent connections (decision D3, option A).

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Medium | Spec-Gap | `suites/quota/test_at_07a_1_...py:138`, `07a_quota/tests/perf_hot_row.rs:363` | PT-07a-1 (HW-REF) and AT-07a-1 (C-LARGE when the blob volume has under about 210 GiB) had no leftover row. | Fixed: PT-07a-1 row in the REF-SRV leftover, with the note that its targets contradict each other (Little's law). AT-07a-1: see the batch report (it ran on this host or has its own row). |
| 2 | Medium | Maintainability | `suites/operator_cli/perfdata.py:97-125`, `suites/worker/h2cases.py:53,87` | `host_line` copied; two `record_measured` with different shapes (raw values vs value/target/fail/verdict). | Accepted for this batch: both shapes are documented where they are written, and the REF-SRV leftover says per suite what its `measurements` hold. A shared perf kit is a follow-up (it touches the worker suite, which needs an H2 run). |
| 3 | Low | Bug | `suites/operator_cli/conftest.py:11` | A failed `api-variant production-intervals` setup skipped the teardown, leaving later suites on production intervals. | Fixed: `try`/`finally`. |
| 4 | Low | Spec-Gap | `07a_quota/tests/perf_hot_row.rs:378-389` | The REF-SRV case gated on the targets too, so TARGET-MISSED failed the run. | Fixed: failure thresholds only, as in the other PT cases. |
| 5 | Low | Bug | `perf_hot_row.rs:173,303-308` | The connection count after the run cannot exceed the pool size, so the bound only catches a leak outside the pool. | Accepted: kept as a leak check; AC-4 states no connection bound for 07a (64 connections is the setup). |
| 6 | Low | Spec-Gap | `server/tests/scheduler_overhead.rs` | The connection count is a lower bound (each due moment's cycles finish before the next tick; 1 ms sampling). | Fixed: stated in the module doc; the engine's spacing is proven independently by `janitor_grid.rs`. |
| 7 | Low | Spec-Gap | `07a_quota/tests/security_scoping.rs` | Ledger calls run in account scope, so RLS would mask a lost `account_id = $1` filter. | Accepted: AC-1 asks that B stays unchanged, which holds through both layers; the admin calls run in system scope and would catch a lost filter. |
| 8 | Low | Robustness | `test_pt_12_1_command_latencies.py:53`, `quotacases.py:46` | `json.loads` on stdout cut to 4,096 characters by `exec-operator`. | Accepted: the existing pattern (AT-12-1); at this scale `doctor --json` fits (the case passed); revisit when findings grow. |
| 9 | Low | Process | `scripts/ci/critical-paths.txt` | The new 08 entries had not been through the coverage gate. | Resolved: the merged-lcov gate ran locally (CI's method): 100%, 95.91%, 98.85%, crate 97.04%, all OK. |
| 10 | Low | Style | several | Fixture repeats `fresh_install`; private imports from `ctl_worker`; a repeated kind mapping in a test; two Rust `host()` formats. | Accepted (no behaviour). |

## Checked and found fine

- RESERVE in `numeric`: same result for every value the old predicate handled; one atomic UPDATE; no other quota
  arithmetic overflows; `security_inputs.rs` fails with the old predicate.
- Janitor engine: the next due moment is always after now (no busy loop); an overrun is followed once, then the grid
  resumes; stop is checked first; position 0 keeps offset 0; offsets stay below the shortest interval; the 13
  production janitors never fall due together; `janitor_grid.rs` fails against the old timing.
- Harness: `quota-drift` canonicalises the id before SQL; the production-intervals file matches what the stack
  shortens; no secret on a command line or in a log; every file under 500 lines.
