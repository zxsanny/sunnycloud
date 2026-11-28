"""PT-12-2 (AZ-3815 AC-4, AC-68) on the stack: what the idle api costs. A fresh install whose api runs the janitors at their
production intervals holds 20 active accounts (DS-29's way: alice and 19 newcomers by invite, `perfdata.accounts`); then
10 minutes pass with no client request. The api container's CPU (e2e-ctl `inspect usage api`: cgroup v2 `cpu.stat`,
every process of the container, its health check included) is read before and after, its janitor cycles from its own
`/metrics` (`janitor_cycles_total`), and its state every 30 s through Docker, never through the api. The media worker
stays up and keeps polling the api for jobs, as it does on any idle install; its polls are part of the CPU measured.

Functional, on any host: the api runs on through the window, no janitor cycle fails, and each janitor due within 10
minutes ran as often as its production interval says (which also proves the variant is in force: at the stack's own
intervals GC alone would run 120 times). The CPU share is recorded with its target, failure threshold and verdict and
the host line (metrics.json `measurements`); the bound (2%, failure above 5%) counts only on REF-SRV (environment.md,
C-REF): NOT-RUN(HW-REF) elsewhere, with a row in the REF-SRV leftover.

Queries per idle janitor cycle, the cycle p95 and the scheduler's database connections are measured in the composition
root over a real PostgreSQL 18 (`src/server/tests/scheduler_overhead.rs`), where each cycle's statements can be told
apart."""
import re
import time

import pytest

import perfdata
from stackkit import parse_metrics, wait_worker_ok

ACCOUNTS = 20
IDLE_SECONDS = 600
CHECK_SECONDS = 30
CPU_PERCENT_TARGET, CPU_PERCENT_FAIL = 2, 5
# The janitors due within the window at their product default intervals (seconds): config table, 02 and 07 defaults.
DUE_EVERY = {"progress_flush": 1, "deletion_purger": 5, "tree_purge": 30, "tree_cascade": 30, "session_reaper": 60,
             "job_reaper": 60, "gc_sweeper": 300, "identity": 300}
CYCLES_FAMILY = "sunnycloud_janitor_cycles_total"
LABEL = re.compile(r'(\w+)="([^"]*)"')


def janitor_cycles(ctl):
    """`{(task, result): cycles}` of the api's `/metrics`."""
    answer = ctl.internal(9090, "/metrics", lines_with=CYCLES_FAMILY)
    assert answer["status"] == 200, answer
    cycles = {}
    for sample, value in parse_metrics(answer["body"]).items():
        labels = dict(LABEL.findall(sample))
        cycles[(labels["task"], labels["result"])] = value
    return cycles


def idle_window(ctl, started_at):
    """Waits out the window without a request to the api, checking every 30 s through Docker that it still runs as the
    same container start; returns the seconds that passed."""
    begun = time.monotonic()
    deadline = begun + IDLE_SECONDS
    while (left := deadline - time.monotonic()) > 0:
        time.sleep(min(CHECK_SECONDS, left))
        state = ctl.call("inspect", service="api")
        assert (state["status"], state["started_at"]) == ("running", started_at), f"the api stopped or restarted: {state}"
    return time.monotonic() - begun


def test_pt_12_2_the_idle_api_runs_every_janitor_on_its_production_interval(production_intervals, record_property):
    # Arrange
    ctl = production_intervals
    perfdata.accounts(ctl, ACCOUNTS)
    wait_worker_ok(ctl)
    started_at = ctl.call("inspect", service="api")["started_at"]
    cycles_before = janitor_cycles(ctl)
    usage_before = ctl.call("inspect", usage="api")

    # Act
    elapsed = idle_window(ctl, started_at)
    usage_after = ctl.call("inspect", usage="api")
    cycles_after = janitor_cycles(ctl)

    # Assert
    cpu_percent = round(100 * (usage_after["cpu_seconds"] - usage_before["cpu_seconds"]) / elapsed, 2)
    ran = {key: cycles_after.get(key, 0) - cycles_before.get(key, 0) for key in cycles_after}
    perfdata.record_measured(record_property, "PT-12-2", {"api_cpu_percent": (cpu_percent, CPU_PERCENT_TARGET, CPU_PERCENT_FAIL)},
                             {"window_s": round(elapsed, 1), "accounts": ACCOUNTS,
                              "cycles": {f"{task}/{result}": n for (task, result), n in sorted(ran.items()) if n}})
    assert {key: n for key, n in ran.items() if key[1] == "failed" and n} == {}, ran
    for task, every in DUE_EVERY.items():
        expected = IDLE_SECONDS // every
        assert abs(ran.get((task, "ok"), 0) - expected) <= 1 + expected // 20, f"{task}: {ran.get((task, 'ok'), 0)} cycles, about {expected} due"


@pytest.mark.not_run("HW-REF", "the api container's CPU <= 5% (target 2%) over 10 idle minutes with 20 accounts counts on "
                               "REF-SRV only (environment.md, C-REF); the functional case records what it measured here")
def test_pt_12_2_the_idle_api_stays_within_5_percent_cpu():
    pass
