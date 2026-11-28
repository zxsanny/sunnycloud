"""PT-12-1 (AZ-3815 AC-3) on the stack: the operator commands at scale. On a fresh install whose api runs the janitors at
their production intervals, DS-29 (500 accounts) and DS-11 (100,000 files in alice's drive) are made through the
product's routes (`perfdata`). Then, serially: `serve` killed and started to its first `/readyz` 200, `admin user list`,
`doctor`, `doctor --json`, `scrub status` and `admin media-stats`.

`serve` goes first: the api container's cgroup starts with it, so its memory peak read right after `doctor` (e2e-ctl
`inspect usage api`, cgroup v2 `memory.peak`) covers the start, `admin user list` and `doctor` together, an upper bound
of what `doctor` held (page cache included). A command's time is what e2e-ctl measured around `docker compose exec`,
the operator's own way to run it; the `/readyz` time counts each poll's ctl round trip. Both err high, never low.

Functional, on any host: every command exits as a healthy install answers, `admin user list` lists all 500 accounts,
`scrub status` counts the 100,000 blobs unscrubbed (the scrub janitor's first cycle is 7 days after the start), no media
job is queued, the api runs on through the commands, and every metric is recorded with its target, failure threshold and verdict and
the host line (metrics.json `measurements`). The bounds (tests.md PT-12-1: `admin user list` 1 s / 3 s, `doctor` 60 s /
180 s, `scrub status` 2 s / 10 s, `serve` to ready 10 s / 30 s, api under 1 GiB during `doctor`) count only on REF-SRV
(environment.md, C-REF): NOT-RUN(HW-REF) elsewhere, with a row in the REF-SRV leftover."""
import json
import time

import pytest

import perfdata
from stackkit import Drive, wait_worker_ok

ACCOUNTS = 500
FILES = 100_000
# Functional deadline of `serve` to ready: far above the 30 s failure threshold, so only a start that hangs fails here.
READY_SECONDS = 120
READY_POLL_SECONDS = 0.1
MIB = 1024 * 1024
DOCTOR_OK = (0, 1)
# Target and failure threshold per metric (seconds, MiB); `None` for a value tests.md gives no bound.
BOUNDS = {
    "serve_to_readyz_s": (10, 30),
    "admin_user_list_s": (1, 3),
    "doctor_s": (60, 180),
    "api_memory_peak_through_doctor_mib": (1024, 1024),
    "doctor_json_s": (None, None),
    "scrub_status_s": (2, 10),
    "admin_media_stats_s": (None, None),
}


def run(ctl, *args):
    return ctl.call("exec-operator", args=list(args))


def seconds(result):
    return round(result["elapsed_ms"] / 1000, 3)


def data(result):
    return json.loads(result["stdout"])["data"]


def serve_to_ready(ctl):
    """`serve` killed, then started as `docker compose start` does: seconds from the start to the first `/readyz` 200."""
    ctl.call("process-kill", service="api", op="kill")
    started = time.monotonic()
    ctl.call("process-kill", service="api", op="start")
    deadline = started + READY_SECONDS
    while True:
        status, body = ctl.ready()
        if status == 200:
            return round(time.monotonic() - started, 3)
        assert time.monotonic() < deadline, f"serve was not ready within {READY_SECONDS} s: {status} {body}"
        time.sleep(READY_POLL_SECONDS)


def test_pt_12_1_operator_commands_answer_with_500_accounts_and_100000_files(production_intervals, record_property):
    # Arrange
    ctl = production_intervals
    alice = perfdata.accounts(ctl, ACCOUNTS)
    tree = perfdata.tree(Drive(alice), FILES)

    # Act
    serve_seconds = serve_to_ready(ctl)
    wait_worker_ok(ctl)
    container = ctl.call("inspect", service="api")
    user_list = run(ctl, "admin", "user", "list")
    doctor = run(ctl, "doctor")
    usage = ctl.call("inspect", usage="api")
    doctor_json = run(ctl, "doctor", "--json")
    scrub_status = run(ctl, "scrub", "status", "--json")
    media_stats = run(ctl, "admin", "media-stats", "--json")
    container_after = ctl.call("inspect", service="api")
    rows = ctl.call("db-probe", query="table_rows")

    # Assert
    measured = {"serve_to_readyz_s": serve_seconds, "admin_user_list_s": seconds(user_list), "doctor_s": seconds(doctor),
                "api_memory_peak_through_doctor_mib": round(usage["memory_peak_bytes"] / MIB, 1),
                "doctor_json_s": seconds(doctor_json), "scrub_status_s": seconds(scrub_status),
                "admin_media_stats_s": seconds(media_stats)}
    perfdata.record_measured(record_property, "PT-12-1", {name: (value, *BOUNDS[name]) for name, value in measured.items()},
                             {"accounts": rows["accounts"], "revisions": rows["revisions"], "blobs": rows["blobs"], **tree})
    assert (rows["accounts"], rows["revisions"]) == (ACCOUNTS, FILES), rows
    assert container_after["started_at"] == container["started_at"], "the api restarted during the commands"
    assert user_list["exit_code"] == 0, user_list
    assert user_list["stdout_lines"] == 1 + ACCOUNTS, f"{user_list['stdout_lines']} lines: one `users:` line and one per account"
    assert doctor["exit_code"] in DOCTOR_OK, doctor
    assert doctor_json["exit_code"] == doctor["exit_code"], (doctor, doctor_json)
    assert [f for f in data(doctor_json)["findings"] if f["level"] == "fail"] == [], doctor_json
    assert scrub_status["exit_code"] == 0, scrub_status
    scrub = data(scrub_status)
    assert (scrub["unscrubbed"], scrub["unavailable"]) == (FILES, 0), scrub
    assert media_stats["exit_code"] == 0, media_stats
    assert set(data(media_stats).values()) <= {0}, f"DS-11 holds no media, yet: {media_stats}"


@pytest.mark.not_run("HW-REF", "admin user list <= 3 s (target 1), doctor <= 180 s (60), scrub status <= 10 s (2), serve to "
                               "/readyz 200 <= 30 s (10) and the api under 1 GiB during doctor, with DS-29 and DS-11, count "
                               "on REF-SRV only (environment.md, C-REF); the functional case records what it measured here")
def test_pt_12_1_command_latencies_and_api_memory_stay_within_their_bounds():
    pass
