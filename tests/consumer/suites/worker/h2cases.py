"""What the worker cases on H2 share: probe answers in the protocol's form, outputs that pass the API's sniffer, and
one file run through FD on the general lane while the interactive slot is gated out (so every job of the file goes to
that one FD, in order).

FD's outputs are protocol traffic: a 1x1 WebP and a bare MP4 `ftyp` box pass the API's sniffer
(`components/08_media_jobs/src/sniff.rs` reads the first 32 bytes) and claim no media outcome."""
import base64
import json
import os
import platform
import time
from datetime import datetime
from pathlib import Path

import blockkit
import mediakit
from fdkit import FAILED_SELF_CHECK
from stackkit import parse_metrics

GATE_SECONDS = 30
JOBS_SECONDS = 60
POLL_SECONDS = 0.25
CLIP = "clip-compliant-front.mp4"
PHOTO = "photo-orientation6.jpg"
WEBP_1X1 = base64.b64decode("UklGRhoAAABXRUJQVlA4TA0AAAAvAAAAEAcQERGIiP4HAA==")
MP4_FTYP = blockkit.MP4_HEAD


def video_stream(width, height, bitrate):
    return {"codec": "h264", "profile": "high", "width": width, "height": height, "rotation": None, "bitrate": bitrate,
            "pix_fmt": "yuv420p", "primaries": "bt709", "transfer": "bt709", "matrix": "bt709"}


def video_probe(duration_ms=60_000, width=1920, height=1080, bitrate=5_000_000, moov_first=True):
    """A clip every compliance axis holds for, unless an argument says otherwise (the worker tests' probes)."""
    return {"kind": "video", "container": "mov,mp4,m4a,3gp,3g2,mj2", "moov_first": moov_first,
            "video": video_stream(width, height, bitrate), "audio": {"codec": "aac"}, "duration_ms": duration_ms}


def photo_probe(width=4000, height=3000):
    return {"kind": "photo", "container": "jpeg", "moov_first": False,
            "video": {"codec": None, "profile": None, "width": width, "height": height, "rotation": None, "bitrate": None,
                      "pix_fmt": None, "primaries": None, "transfer": None, "matrix": None},
            "audio": None, "duration_ms": None}


def marked_photo(media, name, size=None):
    """The fixture photo with a unique tail (its own content hash), padded to `size` bytes when given."""
    data = media.fixture(PHOTO)
    return mediakit.with_marker(data, name if size is None else name.ljust(size - len(data), "x"))


def host_line():
    """The host a measurement ran on, printed next to it: CPU model, logical CPUs and kernel, as the consumer container
    sees them (it shares the host's kernel and CPUs)."""
    cpuinfo = Path("/proc/cpuinfo").read_text(encoding="utf-8").splitlines()
    model = next((line.split(":", 1)[1].strip() for line in cpuinfo if line.startswith("model name")), "CPU model unknown")
    return f"host: {model}, {os.cpu_count()} logical CPUs, kernel {platform.release()}"


def chunks(data):
    return {"chunks": [{"hex": data.hex()}]}


def postable_image():
    return {"image": {"width": 1, "height": 1, "output": {"bytes": chunks(WEBP_1X1)}}}


def postable_transcode():
    return {"transcode": {"probe_of_output": video_probe(), "output": {"bytes": chunks(MP4_FTYP)}}}


# A photo FD probes as one and renders twice into postable outputs: the job closes `derived`.
CLEAN_PHOTO = {"probe": {"default": {"probe": photo_probe()}}, "render_still": {"default": postable_image()}}


# A lane whose FD fails `self_check`: the supervisor's gate keeps that slot from claiming.
GATED = {"self_check": FAILED_SELF_CHECK}


def rendering(render_ms):
    """FD's script for photo jobs on a timed lane: a photo probe, then each render answered after `render_ms`."""
    return {"probe": {"default": {"probe": photo_probe()}},
            "render_still": {"default": {"over_time": {"delay_ms": render_ms, "answer": postable_image()}}}}


def record_measured(record_property, case, values):
    """A perf case's measured values and the host line, kept in metrics.json `measurements` under the test's id (pytest
    discards what a passing test prints) and printed for a failing one."""
    values = {**values, "host": host_line()}
    record_property("measured", values)
    print(f"{case}: {values}")
    return values


def terminal(jobs):
    return sum(jobs[key] for key in ("derived", "skipped_compliant", "obsolete", "dead"))


def fd_on_general(lanes, fd_script):
    """The interactive slot gated out and FD with `fd_script` on the general lane, past its gate: every job goes to
    that one FD, in order."""
    lanes("interactive", {"self_check": FAILED_SELF_CHECK}, restart_worker=False)
    fd = lanes("general", fd_script)
    fd.wait_for(["hello", "self_check"], GATE_SECONDS)
    return fd


def run_file(media, lanes, name, fd_script, fixture=CLIP, ended=2, wanted=None):
    """`fd_on_general`, then commits one file and waits until `ended` of its jobs reached a terminal state, or until
    `wanted(before, after)` holds when given; returns FD's lane, its record and the job counts before and after."""
    fd = fd_on_general(lanes, fd_script)
    before = media.jobs()
    suffix = ".mp4" if fixture.endswith(".mp4") else ".jpg"
    media.commit(f"{name}{suffix}", mediakit.with_marker(media.fixture(fixture), name))
    done = (lambda jobs: wanted(before, jobs)) if wanted else (lambda jobs: terminal(jobs) - terminal(before) >= ended)
    deadline = time.monotonic() + JOBS_SECONDS
    while True:
        after = media.jobs()
        if done(after) or time.monotonic() > deadline:
            return fd, fd.record(), before, after
        time.sleep(POLL_SECONDS)


def requests_of(record, kind):
    return [line for line in record if line["kind"] == kind]


# A clip whose transcode FD holds for HOLD_MS, sending `Alive` meanwhile (the silence watchdog stays quiet), every
# attempt alike; its poster is posted at once. A transcode, not a render: H2's photo timeout is 5 s, the video one 60 s.
HOLD_MS = 12_000
HELD_TRANSCODE = {"probe": {"default": {"probe": video_probe(bitrate=12_000_000)}},
                  "render_still": {"default": postable_image()},
                  "transcode": {"default": {"over_time": {"delay_ms": HOLD_MS, "alive_every_ms": 500,
                                                          "answer": postable_transcode()}}}}


def wait_for_request(fd, kind, seconds=JOBS_SECONDS):
    """FD's requests of `kind` once there is one, or the empty list after `seconds`."""
    deadline = time.monotonic() + seconds
    while not requests_of(fd.record(), kind) and time.monotonic() < deadline:
        time.sleep(POLL_SECONDS)
    return requests_of(fd.record(), kind)


def readiness_item(ctl, name):
    """The status of one `/readyz` item ("ok", "failing"), or None while the worker has no listener. With the
    interactive slot gated out (`run_file`) the overall status is 503 throughout, so a case reads the item it means."""
    status, body = ctl.worker_ops("/readyz")
    if not status:
        return None
    return {check["name"]: check["status"] for check in json.loads(body)["checks"]}.get(name)


# The worker input route as the api logs it: one "request answered" line, with this template, per non-2xx answer.
INPUT_ROUTE = "/api/v1/worker-jobs/{job_id}/input"
OUTPUT_ROUTE = "/api/v1/worker-jobs/{job_id}/outputs/{kind}"


def job_rows(ctl):
    """Every job in creation order: `{job id: {"kind", "status", "attempts", "last_error", "blob"}}` (`last_error` ""
    before any failure). A worker's failure code is free text, so it is what lies between the fourth and the last
    colon."""
    rows = {}
    for value in ctl.call("db-probe", query="job_rows")["values"]:
        job, kind, status, attempts, rest = value.split(":", 4)
        last_error, _, blob = rest.rpartition(":")
        rows[job] = {"kind": kind, "status": status, "attempts": int(attempts), "last_error": last_error, "blob": blob}
    return rows


def new_rows(ctl, before):
    """The rows of the jobs that are not in `before` (a `job_rows` of earlier), in creation order."""
    return {job: row for job, row in job_rows(ctl).items() if job not in before}


def wait_until(read, done, seconds):
    """`read()` once `done(value)` holds, or the last value after `seconds`."""
    deadline = time.monotonic() + seconds
    while True:
        value = read()
        if done(value) or time.monotonic() > deadline:
            return value
        time.sleep(POLL_SECONDS)


def closed_rows(ctl, before, jobs, seconds=JOBS_SECONDS):
    """The rows of the jobs not in `before` once `jobs` of them exist and none is queued or running (or what is there
    after `seconds`)."""
    deadline = time.monotonic() + seconds
    while True:
        rows = new_rows(ctl, before)
        done = len(rows) >= jobs and all(r["status"] in ("succeeded", "dead") for r in rows.values())
        if done or time.monotonic() > deadline:
            return rows
        time.sleep(POLL_SECONDS)


def wait_for_row(ctl, wanted, seconds=JOBS_SECONDS):
    """The first `(job id, row)` of `job_rows` for which `wanted(job id, row)` holds, or `(None, None)` after
    `seconds`."""
    deadline = time.monotonic() + seconds
    while True:
        found = next(((job, row) for job, row in job_rows(ctl).items() if wanted(job, row)), None)
        if found or time.monotonic() > deadline:
            return found or (None, None)
        time.sleep(POLL_SECONDS)


def input_errors(ctl, after=0.0):
    """The api's non-2xx answers on the worker input route logged after `after` (seconds since the epoch), oldest first:
    `(time, status)`. ctl returns the newest 4 KiB of matching lines and the api log lives as long as its container, so
    a case marks the time of the newest answer before it acts instead of counting lines."""
    tail = ctl.call("inspect", logs="api", lines_with=INPUT_ROUTE)["log_tail"]
    lines = [json.loads(line) for line in tail.splitlines() if line.startswith("{")]
    answers = [(datetime.fromisoformat(line["ts"]).timestamp(), line["status"]) for line in lines
               if line.get("msg") == "request answered"]
    return [answer for answer in answers if answer[0] > after]


def gate_out_both_lanes(ctl, lanes):
    """Both lanes on FD failing `self_check`: the supervisor claims nothing, so a job waits `queued`."""
    lanes("interactive", {"self_check": FAILED_SELF_CHECK}, restart_worker=False)
    lanes("general", {"self_check": FAILED_SELF_CHECK})
    assert ctl.wait_worker_readyz(503, GATE_SECONDS) == 503


def settled_scratch(ctl, job, lane="general", seconds=JOBS_SECONDS):
    """The lane's scratch entries, listed while `job` is not running and its row stays the same around the listing,
    so the folder of an attempt in flight is not taken for one left behind."""
    deadline = time.monotonic() + seconds
    while True:
        before = job_rows(ctl)[job]
        entries = ctl.call("inspect", scratch=lane)["entries"]
        if (before["status"] != "running" and job_rows(ctl)[job] == before) or time.monotonic() > deadline:
            return entries
        time.sleep(POLL_SECONDS)


def lease_samples(ctl, seconds, poll_seconds=0.1):
    """`(host ms, lease expiry ms)` of the running job, sampled for `seconds`."""
    samples = []
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        samples.append((time.monotonic() * 1000, ctl.call("db-probe", query="running_lease_ms")["lease_ms"]))
        time.sleep(poll_seconds)
    return samples


def heartbeat_gaps(samples):
    """The gaps (ms) between the new lease expiries: each heartbeat sets `now + lease`, so the expiries' own spacing is
    the heartbeat cadence on the server's clock, whatever the sampling delay."""
    expiries = []
    for _, lease in samples:
        if lease > 0 and (not expiries or lease != expiries[-1]):
            expiries.append(lease)
    return [b - a for a, b in zip(expiries, expiries[1:])]


def status_report(ctl):
    """The latest status report: `decoder_ok`, `image_age_days`, `seen_ms` (-1 each before any)."""
    return ctl.call("db-probe", query="worker_status_report")


def next_report(ctl, after, seconds=3):
    """The first report newer than `after`, and how long it took to come (or the old one after `seconds`)."""
    started = time.monotonic()
    while True:
        report = status_report(ctl)
        if report["seen_ms"] != after["seen_ms"] or time.monotonic() - started > seconds:
            return report, time.monotonic() - started
        time.sleep(POLL_SECONDS)


# The API test image's one-shot worker transfer hold (AZ-4381) on its `:9091` listener.
HOLD_PATH = "/test/worker-hold"


def arm_hold(ctl, route, after_bytes, kind=None):
    """Parks the next worker `input` answer or `output` body (of `kind`, when given) after `after_bytes` bytes."""
    body = {"route": route, "after_bytes": after_bytes, **({"kind": kind} if kind else {})}
    answer = ctl.internal(9091, HOLD_PATH, method="POST", headers={"Content-Type": "application/json"},
                          body=json.dumps(body))
    assert answer.get("status") == 204, answer


def hold_status(ctl):
    """`{"armed", "held", "job_id", "bytes"}` of the hold."""
    answer = ctl.internal(9091, HOLD_PATH)
    assert answer.get("status") == 200, answer
    return json.loads(answer["body"])


def release_hold(ctl):
    """Lets a parked stream go on (a no-op when nothing is held)."""
    answer = ctl.internal(9091, HOLD_PATH, method="DELETE")
    assert answer.get("status") in (200, 204), answer


def wait_held(ctl, seconds=JOBS_SECONDS):
    """The hold's status once a stream waits in it, or the last status after `seconds`."""
    deadline = time.monotonic() + seconds
    while True:
        status = hold_status(ctl)
        if status["held"] or time.monotonic() > deadline:
            return status
        time.sleep(POLL_SECONDS)


def api_requests(ctl, route, method):
    """The api's answers on `route` (a route template) for `method`, by status class (`{"2xx": n}`): its
    `http_requests_total` series, read from its metrics through ctl's line filter."""
    answer = ctl.internal(9090, "/metrics", lines_with=f'route="{route}"')
    assert answer.get("status") == 200, answer
    counts = {}
    for name, value in parse_metrics(answer["body"]).items():
        if name.startswith("sunnycloud_http_requests_total{") and f'method="{method}"' in name:
            status = name.split('status_class="', 1)[1].split('"', 1)[0]
            counts[status] = counts.get(status, 0) + value
    return counts


def derived_order(ctl, content_hash):
    """The kinds of a file's derived rows in the order they were stored."""
    values = ctl.call("db-probe", query="derived_order")["values"]
    return [kind for stored, kind in (value.split(":") for value in values) if stored == content_hash]


def worker_jobs_total(ctl, kind, result):
    """The supervisor's `jobs_total{kind, result}` sample (0 before the first such job)."""
    return ctl.worker_metrics().get(f'sunnycloud_jobs_total{{kind="{kind}",result="{result}"}}', 0.0)
