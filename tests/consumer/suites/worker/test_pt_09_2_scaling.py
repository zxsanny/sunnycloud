"""PT-09-2 (AC-11) on H2: a second supervisor/decoder pair raises throughput on the same queue. 400 photo jobs run on one
supervisor, then 400 more on two. FD stands in on the general lane of each pair and answers each render after 100 ms,
so every job costs 200 ms of decoder time (two renders); the interactive lanes are gated out, so each supervisor runs
one slot and the comparison is one slot against two.

Functional, on any host: every job closes `succeeded` at its first attempt and no job reaches two decoders (each job id
is in one FD record only): 0 duplicate claims. The throughput of each phase runs from the first render FD sees to the
last job closed, and is printed. The ratio bound (>= 1.7, target 1.9) counts only on REF-CPU4 (environment.md, C-REF):
here it is NOT-RUN(HW-REF), with a row in the REF-SRV leftover."""
import time

import pytest

import mediakit
from fdkit import FAILED_SELF_CHECK, job_requests
from h2cases import PHOTO, closed_rows, job_rows, photo_probe, postable_image, wait_until

JOBS = 400
RENDER_MS = 100
RUN_SECONDS = 600
START_SECONDS = 60
GATED = {"self_check": FAILED_SELF_CHECK}
RENDERING = {"probe": {"default": {"probe": photo_probe()}},
             "render_still": {"default": {"over_time": {"delay_ms": RENDER_MS, "answer": postable_image()}}}}


def queue_photos(media, phase):
    for i in range(JOBS):
        media.commit(f"pt-09-2-{phase}-{i}.jpg", mediakit.with_marker(media.fixture(PHOTO), f"pt-09-2-{phase}-{i}"))


def run_phase(stack_ctl, lanes, rows_before, general_lanes):
    """Starts FD with the rendering script on `general_lanes` (each supervisor restarted on it), then waits for the
    queued jobs to close; `(rows, seconds, records)` from the first render seen to the last job closed."""
    fds = [lanes(lane, RENDERING, restart_worker=False) for lane in general_lanes]
    for fd in fds:
        stack_ctl.restart_worker(fd.worker)
    wait_until(lambda: any(job_requests(fd) for fd in fds), bool, START_SECONDS)
    started = time.monotonic()
    rows = closed_rows(stack_ctl, rows_before, JOBS, RUN_SECONDS)
    seconds = time.monotonic() - started
    return rows, seconds, [fd.record() for fd in fds]


def jobs_per_decoder(records):
    """The job ids each FD record rendered for."""
    return [{line["job"] for line in record if line["kind"] == "render_still"} for record in records]


def test_pt_09_2_two_supervisors_share_the_queue_without_a_duplicate_claim(stack_ctl, media, lanes, two_pairs):
    # Arrange: every lane gated, so the queued jobs wait for the phase to start.
    for lane in ("interactive", "interactive-b", "general-b"):
        lanes(lane, GATED, restart_worker=False)
    lanes("general", GATED, restart_worker=False)
    stack_ctl.restart_worker("worker")
    stack_ctl.restart_worker("worker-b")
    before_one = job_rows(stack_ctl)
    queue_photos(media, "one")

    # Act
    one, one_seconds, one_records = run_phase(stack_ctl, lanes, before_one, ["general"])
    lanes("general", GATED)
    before_two = job_rows(stack_ctl)
    queue_photos(media, "two")
    two, two_seconds, two_records = run_phase(stack_ctl, lanes, before_two, ["general", "general-b"])

    # Assert
    rates = (len(one) / one_seconds, len(two) / two_seconds)
    print(f"PT-09-2: {rates[0]:.2f} then {rates[1]:.2f} jobs/s, ratio {rates[1] / rates[0]:.2f}")
    for phase, rows in (("one", one), ("two", two)):
        assert len(rows) == JOBS, f"phase {phase}: {len(rows)} of {JOBS} jobs"
        assert {(row["status"], row["attempts"]) for row in rows.values()} == {("succeeded", 1)}, phase
    general, general_b = jobs_per_decoder(two_records)
    assert general & general_b == set(), "a job reached both decoders"
    assert general_b and general, "phase two did not use both pairs"
    assert jobs_per_decoder(one_records)[0] == set(one), "phase one's jobs did not all run on the one decoder"
    assert general | general_b == set(two)


@pytest.mark.not_run("HW-REF", "the 1.7 throughput ratio (target 1.9) counts on REF-CPU4 only (environment.md, C-REF); "
                               "the functional case prints the ratio measured here")
def test_pt_09_2_the_second_pair_raises_throughput_by_at_least_1_7():
    pass
