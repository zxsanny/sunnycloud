"""AT-09-2 (AC-71) on H2 with the real decoders and two supervisor/decoder pairs on one queue: one supervisor, picked at
random, is killed (SIGKILL) while its general decoder transcodes, and started again only after the other has closed
every job it could. Every job of the 20 transcode files ends `succeeded`, or `dead` with a hostile-class code; each
file has exactly one derived row per kind and no derived blob is left unreferenced; the four scratch volumes are empty
and no decoder runs anything but its runner.

The kill lands inside a transcode as in IT-09-14 (decision D4 of AZ-3878): the victim's general decoder runs at half a
CPU until the kill, which comes while its ffmpeg writes `result.mp4`. The other pair proves it kept running by closing
the jobs of the second half of the files, committed after the kill, while the victim is down. The files are copies of
the non-compliant clip, each with its own marker (a new content hash, so a new job key each); DS-08's mixed corpus is
E-31's. The killed job is reclaimed after its 6 s lease, by whichever supervisor claims first."""
import collections
import random

import mediakit
from h2cases import closed_rows, derived_order, job_rows, new_rows, wait_until

FILES = 20
JOBS_PER_FILE = 2  # the poster and the transcode
NONCOMPLIANT = "clip-noncompliant.mp4"
SLOW_CPUS = 0.5
RUN_SECONDS = 300
READY_SECONDS = 90
SETTLE_SECONDS = 30
# The victim's general decoder, and the scratch lanes of each pair.
PAIRS = {"worker": ("decoder-general", ("interactive", "general")),
         "worker-b": ("decoder-general-b", ("interactive-b", "general-b"))}
DECODERS = ("decoder-interactive", "decoder-general", "decoder-interactive-b", "decoder-general-b")
AT_REST = frozenset({"docker-init", "decoder-runner"})
# The permanent decoder outcomes of 09 description.md "Retry inside the claim" (worker `decode_stop`, and the safe-open
# refusal); `EncoderFailed` is not hostile-class.
HOSTILE_CLASS = frozenset({"Unsupported", "Corrupt", "LimitExceeded", "OutputInvalid", "Stalled", "output_rejected"})


def commit_files(media, first, last):
    return [media.commit(f"at-09-2-{i}.mp4", mediakit.with_marker(media.fixture(NONCOMPLIANT), f"at-09-2-{i}"))
            for i in range(first, last)]


def writing_a_transcode(ctl, decoder):
    return [p for p in ctl.call("inspect", processes=decoder)["processes"]
            if p["comm"] == "ffmpeg" and "result.mp4" in p["args"]]


def strays(ctl):
    return [(decoder, p["comm"]) for decoder in DECODERS for p in ctl.call("inspect", processes=decoder)["processes"]
            if p["comm"] not in AT_REST]


def scratch(ctl):
    return {lane: ctl.call("inspect", scratch=lane)["entries"] for _, lanes in PAIRS.values() for lane in lanes}


def test_at_09_2_a_supervisor_killed_during_a_transcode_loses_and_duplicates_nothing(stack_ctl, media, two_pairs):
    # Arrange
    seed = random.SystemRandom().randrange(2**32)
    victim = random.Random(seed).choice(sorted(PAIRS))
    other = next(name for name in PAIRS if name != victim)
    decoder = PAIRS[victim][0]
    other_started = stack_ctl.call("inspect", service=other)["started_at"]
    rows_before = job_rows(stack_ctl)
    previous = stack_ctl.call("cpu-limit", service=decoder, cpus=SLOW_CPUS)["previous_cpus"]

    # Act
    try:
        first_half = commit_files(media, 0, FILES // 2)
        writing = wait_until(lambda: writing_a_transcode(stack_ctl, decoder), bool, RUN_SECONDS)
        stack_ctl.call("process-kill", service=victim, op="kill")
    finally:
        stack_ctl.call("cpu-limit", service=decoder, cpus=previous)
    second_half = commit_files(media, FILES // 2, FILES)
    during_outage = closed_rows(stack_ctl, rows_before, JOBS_PER_FILE * FILES, RUN_SECONDS)
    other_ready = stack_ctl.wait_worker_readyz(200, READY_SECONDS, other)
    stack_ctl.call("process-kill", service=victim, op="start")
    victim_ready = stack_ctl.wait_worker_readyz(200, READY_SECONDS, victim)
    rows = closed_rows(stack_ctl, rows_before, JOBS_PER_FILE * FILES, RUN_SECONDS)
    refs = wait_until(lambda: stack_ctl.call("db-probe", query="blob_refs"), lambda r: r["unreferenced"] == 0,
                      SETTLE_SECONDS)
    left = wait_until(lambda: scratch(stack_ctl), lambda lanes: not any(lanes.values()), SETTLE_SECONDS)

    # Assert
    context = f"victim {victim} (seed {seed})"
    assert writing, f"{context}: no transcode ran on {decoder}"
    assert (other_ready, stack_ctl.call("inspect", service=other)["started_at"]) == (200, other_started), context
    assert len(during_outage) == JOBS_PER_FILE * FILES and all(
        row["status"] in ("succeeded", "dead") for row in during_outage.values()), \
        f"{context}: the other pair did not close every job while the victim was down: {during_outage}"
    assert victim_ready == 200, context
    ended = [(row["kind"], row["status"], row["last_error"]) for row in rows.values()]
    assert all(status == "succeeded" or (status == "dead" and code in HOSTILE_CLASS) for _, status, code in ended), ended
    assert any(row["attempts"] == 2 for row in rows.values() if row["kind"] == "transcode"), \
        f"{context}: no transcode was reclaimed, so the kill did not land in one: {new_rows(stack_ctl, rows_before)}"
    per_key = collections.Counter((photo["content_hash"], kind) for photo in first_half + second_half
                                  for kind in derived_order(stack_ctl, photo["content_hash"]))
    assert [key for key, count in per_key.items() if count != 1] == [], per_key
    # A succeeded poster stores its thumbnail, a succeeded transcode its transcode: one derived row each.
    assert len(per_key) == sum(status == "succeeded" for _, status, _ in ended), (per_key, ended)
    assert refs["unreferenced"] == 0, refs
    assert left == {lane: [] for lane in left}, left
    assert strays(stack_ctl) == []
