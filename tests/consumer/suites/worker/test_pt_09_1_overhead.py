"""PT-09-1 (AC-10) on H2: what the supervisor itself costs per photo job. 2,000 photos of DS-03 size (3 MiB: the fixture
photo padded, each with its own marker, so 2,000 job keys) are uploaded block by block while both lanes are gated out;
then FD on the general lane answers each render after 50 ms and one supervisor runs them on that slot alone (the
interactive slot stays gated out). FD's scripted time per job is its two renders, 100 ms; the rest of the wall time per
job is counted as the supervisor's: claim, fetch and hash of 3 MiB, handshake, two posts, close. It also holds FD's own
hash of the input before each of its three answers per job and the harness's job polling on the same host, so the
value errs high, never low.

Functional, on any host: every job closes `succeeded` at its first attempt, FD renders each job exactly twice (no
duplicate claim) and the supervisor runs as one process throughout. Measured from the first job request FD sees to the
last job closed, and recorded with the host line (metrics.json `measurements`): supervisor time per job above FD time,
jobs/s, the supervisor's peak RSS (`VmHWM` since its start, e2e-ctl `inspect usage`) and its CPU share. The bounds
(<= 150 ms, >= 3 jobs/s, <= 128 MiB, < 50% of a core) count only on REF-SRV/REF-CPU4 (environment.md, C-REF):
NOT-RUN(HW-REF) elsewhere, with a row in the REF-SRV leftover."""
import collections
import io
import time

import pytest

from fdkit import job_requests
from h2cases import (closed_rows, gate_out_both_lanes, job_rows, marked_photo, record_measured, rendering,
                     wait_until)

JOBS = 2_000
PHOTO_BYTES = 3 * 1024 * 1024
RENDER_MS = 50
RENDERS_PER_JOB = 2
RUN_SECONDS = 1_800
START_SECONDS = 60
MIB = 1024 * 1024


def test_pt_09_1_one_supervisor_closes_2000_photo_jobs_without_a_duplicate_claim(stack_ctl, media, lanes,
                                                                                  record_property):
    # Arrange: both lanes gated, so the jobs wait queued until FD renders.
    gate_out_both_lanes(stack_ctl, lanes)
    rows_before = job_rows(stack_ctl)
    for i in range(JOBS):
        media.commit_blocks(f"pt-09-1-{i}.jpg", io.BytesIO(marked_photo(media, f"pt-09-1-{i}", PHOTO_BYTES)))
    fd = lanes("general", rendering(RENDER_MS))
    assert wait_until(lambda: job_requests(fd), bool, START_SECONDS), f"FD saw no job request in {START_SECONDS} s"
    start = stack_ctl.call("inspect", usage="worker")
    started = time.monotonic()

    # Act
    rows = closed_rows(stack_ctl, rows_before, JOBS, RUN_SECONDS)
    seconds = time.monotonic() - started
    end = stack_ctl.call("inspect", usage="worker")

    # Assert
    assert len(rows) == JOBS, f"{len(rows)} of {JOBS} jobs in {RUN_SECONDS} s"
    record_measured(record_property, "PT-09-1", {
        "jobs_per_second": round(JOBS / seconds, 2),
        "supervisor_ms_per_job_above_fd": round(1000 * seconds / JOBS - RENDERS_PER_JOB * RENDER_MS, 1),
        "peak_rss_mib": round(end["peak_rss_bytes"] / MIB, 1),
        "cpu_share_of_one_core": round((end["cpu_seconds"] - start["cpu_seconds"]) / seconds, 3)})
    assert {(row["status"], row["attempts"]) for row in rows.values()} == {("succeeded", 1)}
    renders = collections.Counter(line["job"] for line in fd.record() if line["kind"] == "render_still")
    assert set(renders) == set(rows) and set(renders.values()) == {RENDERS_PER_JOB}, renders.most_common(3)
    assert end["pid"] == start["pid"], "the supervisor restarted during the run"


@pytest.mark.not_run("HW-REF", "supervisor time per job above FD <= 150 ms, >= 3 jobs/s, RSS <= 128 MiB and CPU < 50% "
                               "of a core count on REF-SRV/REF-CPU4 only (environment.md, C-REF); the functional case "
                               "records what it measured here")
def test_pt_09_1_the_supervisors_overhead_memory_and_cpu_stay_within_their_bounds():
    pass
