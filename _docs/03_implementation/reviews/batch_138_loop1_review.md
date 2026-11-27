# Code Review Report

**Batch**: 138, AZ-4391 (second supervisor pair, AT-09-2, PT-09-2) | **Date**: 2026-11-27 | **Verdict**: PASS_WITH_WARNINGS after one auto-fix round (one High bug and one Low fixed, none left open)

Reviewed after a session takeover: the code was finished and run on H2 by the session before (13:43-13:52 UTC, 69
passed, 2 skipped, no code file changed after the run started); the review and the commit had not run.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | High | Bug | `tests/tools/e2e-ctl/ctl_security.py` (`LOG_SERVICES`) | `secret-scan` named `worker-b` and the `-b` decoders on every stack. They are defined only in `compose.h2.yml`, and `docker compose logs` exits 1 with `no such service` for a name the stack lacks (checked on a scratch compose file), so the scan failed on the `core` harness: the operator CLI's secret check (`test_operator_cli.py:87`) would break. AC-3: without `pair2` nothing changes. | Fixed: the pair's services are read only when `compose config --services` lists them; the nine base services stay unconditional. Proving test `test_secret_scan_reads_the_second_pairs_logs_only_on_a_stack_that_defines_it` failed before the fix and passes after it. |
| 2 | Low | Maintainability | `tests/consumer/suites/worker/conftest.py` (`lanes`) | PT-09-2 takes the `general` lane three times; the teardown swapped it back three times (each a stop, a start and a health wait). | Fixed: each lane is swapped back once. |

## Checked and found fine

- AC-1 (AT-09-2): the victim is drawn at random with the seed in every failure message; the kill lands while the
  victim's general decoder writes `result.mp4` (half a CPU, set back in `finally`); the other pair must close all 40
  jobs, the killed one after its lease, before the victim restarts, and must not have restarted itself; endings are
  `succeeded` or `dead` with a hostile-class code; one derived row per key and no unreferenced blob; four scratch
  volumes empty; no decoder runs anything but its runner.
- AC-2 (PT-09-2): 400 jobs per phase, 100 ms per render and two renders per job; attempts all 1 and no job id in two
  FD records (0 duplicate claims); both decoders used in phase two; the ratio case is `NOT-RUN(HW-REF)` with its row in
  the REF-SRV leftover; the measured ratio is printed, never reported as a pass.
- AC-3: `pair2` is a compose profile; `run.sh` enables it for `build`/`down` only, `up` names its services; the
  `_compose` profile flags are harmless on `core` (no `pair2` service is named there except by the pair's own ops).
  Each new ctl argument is refused with 400 before any docker call (host unit tests).
- `ctl_security.py` is a move of `secret_scan`/`db_role_check` out of `ctl_actions.py` (it was at 498 of 500 lines),
  unchanged apart from finding 1; no import cycle (`ctl_security` imports `ctl_worker` constants only).
- `h2cases.wait_until` replaces the swap-race case's local `settled`; behaviour is the same.
- File lengths: all under 500 (largest `test_ctl_actions.py` 473).
- Security quick-scan: no secret on a command line; the pair runs the first pair's image, hardening and limits through
  `extends`.

## Not re-run on H2

Findings 1 and 2 change only the `secret-scan` service list and the `lanes` teardown. They are covered by the host
unit tests here; their first H2 run is batch 139's (ST-09-1 and the FD cases use both).
