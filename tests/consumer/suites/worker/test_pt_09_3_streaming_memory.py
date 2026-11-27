"""PT-09-3 (AC-72, AC-25) on H2: a 1 GiB input streams through the supervisor. DS-25 (`blockkit.ds25`: 1 GiB dense,
seeded, with an MP4 head so the API types it a video) is uploaded block by block from disk and committed with the
default `worker_max_input_video` (10 GiB). Both jobs of the clip (poster and transcode) go to FD on the general lane,
which probes it as a compliant clip: the supervisor fetches the whole input for each job.

The worker runs the variant `silence-default` (the decoder silence timeout at its product default): FD hashes the whole
input before its first answer, a harness cost that H2's 1 s window would turn into a `Stalled` job.

Functional, on any host: every input FD is handed is DS-25 (its size, and its file hash equal to the manifest's and to
the content hash the API reports); both jobs close `succeeded` at their first attempt; the supervisor is one process
throughout; its peak RSS (`VmHWM` since its start, before the upload), recorded with the host line (metrics.json
`measurements`), stays under a quarter of the input, so it never held the input in memory. The bound (<= 128 MiB,
target 64) counts only on REF-SRV (environment.md, C-REF): NOT-RUN(HW-REF) elsewhere, with a row in the REF-SRV
leftover."""
import os

import pytest

import blockkit
from h2cases import (closed_rows, fd_on_general, job_rows, postable_image, postable_transcode, record_measured,
                     video_probe)

JOBS = 2  # the poster and the transcode
RUN_SECONDS = 600
MIB = 1024 * 1024
# "Far below the input size" on any host: a supervisor that held the input, or a large part of it, would pass this.
FUNCTIONAL_PEAK_BYTES = blockkit.DS25_SIZE // 4
DATA_DIR = os.path.join(os.environ.get("E2E_RESULTS_DIR", "/results"), "data")
SCRIPT = {"probe": {"default": {"probe": video_probe()}}, "render_still": {"default": postable_image()},
          "transcode": {"default": postable_transcode()}}


def test_pt_09_3_a_1_gib_input_reaches_the_decoder_whole_without_the_supervisor_holding_it(stack_ctl, media,
                                                                                         worker_variant, lanes,
                                                                                         record_property):
    # Arrange
    path, manifest = blockkit.ds25(DATA_DIR)
    worker_variant("silence-default")
    fd = fd_on_general(lanes, SCRIPT)
    start = stack_ctl.call("inspect", usage="worker")
    rows_before = job_rows(stack_ctl)

    # Act
    with open(path, "rb") as source:
        committed = media.commit_blocks("pt-09-3-ds-25.mp4", source)
    rows = closed_rows(stack_ctl, rows_before, JOBS, RUN_SECONDS)
    end = stack_ctl.call("inspect", usage="worker")

    # Assert
    record_measured(record_property, "PT-09-3", {"peak_rss_mib": round(end["peak_rss_bytes"] / MIB, 1),
                                                 "input_mib": manifest["size"] // MIB})
    inputs = [line["input"] for line in fd.record() if line.get("input")]
    assert committed["content_hash"] == manifest["file_hash"]
    assert len(rows) == JOBS and {(row["status"], row["attempts"]) for row in rows.values()} == {("succeeded", 1)}, rows
    assert inputs, "FD was handed no input"
    assert {(seen["bytes"], seen["hash"]) for seen in inputs} == {(manifest["size"], manifest["file_hash"])}, inputs
    assert end["pid"] == start["pid"], "the supervisor restarted during the run"
    assert end["peak_rss_bytes"] < FUNCTIONAL_PEAK_BYTES, end


@pytest.mark.not_run("HW-REF", "peak RSS <= 128 MiB (target 64) for DS-25 counts on REF-SRV only (environment.md, "
                               "C-REF); the functional case records the peak measured here")
def test_pt_09_3_the_supervisors_peak_rss_stays_within_128_mib():
    pass
