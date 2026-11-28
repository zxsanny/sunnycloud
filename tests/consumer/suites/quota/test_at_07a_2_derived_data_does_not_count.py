"""AT-07a-2 (AZ-3772 AC-6; AC-74 counting rule) on the stack with the real worker and decoders: thumbnails, previews
and transcodes never count against the quota. alice uploads 20 photos and the compliant clip; her `used` must equal the
sum of the original sizes, byte for byte, right after the uploads and again after every media job has closed. Then the
harness adds 777 to her `used_bytes` (e2e-ctl `quota-drift`) and `sunnycloud doctor --json` reports the drift for her
account, where before it reported none.

Data: DS-03 and DS-07 are E-31's corpora and not in the harness yet, so the stand-ins are the harness's own fixtures
(`tests/tools/gen_media.py`): the fixture photo, each copy with its own marker and padded to a DS-03 size between 2.5
and 5 MB (as PT-09-1 does), and the compliant clip with its index first (DS-07's recipe at 2 s and 720p). DS-07 gets a
poster and no transcode, so the non-compliant clip is added: its transcode is the derived output the counting rule
names that the others do not produce. Photos above one 2 MiB block go through an upload session, so the commit path
that releases a reservation into `used` is part of what is counted. The waits poll the thumbnail states and the job
counts with deadlines; doctor's exit code for a drift finding is IT-12-15's and is not asserted here.
"""
import io
import time

import blockkit
import mediakit
from quotacases import doctor_findings

PHOTOS = 20
PHOTO = "photo-orientation6.jpg"
CLIPS = ("clip-compliant-front.mp4", "clip-noncompliant.mp4")
SMALLEST_PHOTO = 2_500_000
PHOTO_STEP = 125_000
# Jobs: one per photo (thumb and preview), two per clip (poster, transcode).
JOBS = PHOTOS + 2 * len(CLIPS)
DERIVED = {"thumb": PHOTOS + len(CLIPS), "preview": PHOTOS, "transcode": 1}
DRIFT = 777
ORIGIN = {"Origin": "https://sunnycloud.test"}
STATES_SECONDS = 240
POLL_SECONDS = 1.0


def photo(media, index):
    """The fixture photo with its own marker, padded to a DS-03 size."""
    data = media.fixture(PHOTO)
    name = f"at-07a-2-{index}"
    return mediakit.with_marker(data, name.ljust(SMALLEST_PHOTO + index * PHOTO_STEP - len(data), "x"))


def upload(media, name, data):
    """One committed file: through an upload session above one block, as a small upload otherwise."""
    if len(data) > blockkit.BLOCK_SIZE:
        return media.commit_blocks(name, io.BytesIO(data))
    return media.commit(name, data)


def wait_all_ready(media, hashes, seconds=STATES_SECONDS):
    """Polls the thumbnail states of every file until each is `ready`; returns the last states seen."""
    deadline = time.monotonic() + seconds
    while True:
        status, body = media.browser.api("/api/v1/thumbnail-states", "POST", {"content_hashes": hashes}, ORIGIN)
        assert status == 200, body
        states = body["states"]
        if all(states.get(h) == "ready" for h in hashes) or time.monotonic() > deadline:
            return states
        time.sleep(POLL_SECONDS)


def drift_findings(ctl):
    """The findings of doctor's `quota_drift` check."""
    _, findings = doctor_findings(ctl)
    return [f for f in findings if f["check"] == "quota_drift"]


def test_at_07a_2_thumbnails_and_transcodes_do_not_count_and_doctor_reports_injected_drift(stack_ctl, alice):
    # Arrange
    media = alice.media
    files = {f"at-07a-2-{i}.jpg": photo(media, i) for i in range(PHOTOS)}
    files.update({f"at-07a-2-{name}": media.fixture(name) for name in CLIPS})
    original_bytes = sum(len(data) for data in files.values())

    # Act
    committed = [upload(media, name, data) for name, data in files.items()]
    after_uploads = alice.quota()
    states = wait_all_ready(media, [ref["content_hash"] for ref in committed])
    jobs = media.wait_jobs_closed(closed=JOBS)
    after_jobs = alice.quota()
    derived = media.derived()
    clean = drift_findings(stack_ctl)
    edited = stack_ctl.call("quota-drift", account=alice.id)
    drifted_quota = alice.quota()
    drifted = drift_findings(stack_ctl)

    # Assert: the uploads count once, the derived files never.
    assert set(states.values()) == {"ready"}, states
    assert (jobs["queued"], jobs["running"], jobs["dead"]) == (0, 0, 0), jobs
    assert {kind: derived[kind] for kind in DERIVED} == DERIVED, derived
    assert (after_uploads["used"], after_uploads["reserved"]) == (original_bytes, 0), after_uploads
    assert (after_jobs["used"], after_jobs["reserved"]) == (original_bytes, 0), after_jobs
    # Doctor saw no drift before the harness made one, and names alice's account with both values after.
    assert [f["level"] for f in clean] == ["ok"], clean
    assert edited["edited"] == 1, edited
    assert drifted_quota["used"] == original_bytes + DRIFT, drifted_quota
    expected = f"account {alice.id}: stored usage {original_bytes + DRIFT} bytes, computed {original_bytes} bytes"
    assert [(f["level"], f["message"]) for f in drifted] == [("warn", expected)], drifted
