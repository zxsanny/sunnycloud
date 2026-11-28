"""AT-08-1 (AZ-3848 AC-8; AC-10) on the Compose `core` profile, with the real supervisor and both real decoders: while
alice's bulk import of 500 photos (`import_hint`) waits in the image lane, bob uploads 10 photos one at a time. The
import's jobs have priority 1; each of bob's photos is claimed before any import job that was still queued when it
arrived, reaches `ready`, and its small thumbnail is a 320 px WebP with the dimensions swapped for EXIF orientations 6
and 8. No fake supervisor or decoder.

The interactive photos come from a second account, as in NFT-PERF-14: an account with more than `bulk_queue_threshold`
(200) queued jobs gets bulk priority for every new job (IT-08-3), so alice's own photos would queue behind her import.
The photos are variants of the `gen_media.py` JPEG (stored 2400x1800, EXIF orientation 6) with the orientation tag
rewritten and a unique tail; the DS-03 and DS-04 corpora (and their HEIC files) are E-31's and not made here. The 5 s
p95 and the 15 min bulk bound are NFT-PERF-13 and NFT-PERF-14 (C-REF); the times measured here are recorded only.

"No bulk job claimed before it" is read from the job rows (e2e-ctl `db-probe` `job_queue_rows`): right after each of
bob's commits the import jobs still queued are noted, and in every probe that shows bob's job still queued none of them
may have left `queued`.
"""
import struct
import time
import uuid

import pytest
from blake3 import blake3

import blockkit
import mediakit
from stackkit import Browser, Drive, operator_token

SOURCE = "photo-orientation6.jpg"
BULK_PHOTOS = 500
COMMIT_BATCH = 100
ORIENTATIONS = (1, 6, 8, 3, 6, 8, 1, 8, 6, 3)
SWAPPED = {5, 6, 7, 8}
THUMB_EDGE = 320
STORED = (2400, 1800)
CLAIM_SECONDS = 60
READY_SECONDS = 60
POLL_SECONDS = 0.2
# The Orientation entry `gen_media.py` writes: tag 0x0112, type SHORT, count 1, then the value.
ORIENTATION_ENTRY = b"\x01\x12\x00\x03\x00\x00\x00\x01"


def with_orientation(jpeg, orientation):
    """The JPEG with the value of its one EXIF Orientation entry set to `orientation`."""
    at = jpeg.find(ORIENTATION_ENTRY)
    assert at > 0 and jpeg.find(ORIENTATION_ENTRY, at + 1) < 0, "the fixture has one EXIF Orientation entry"
    value = at + len(ORIENTATION_ENTRY)
    return jpeg[:value] + struct.pack(">H", orientation) + jpeg[value + 2:]


def content_hash(data):
    """The server's content hash of a one-block file (`blockkit.file_hash` over its one BLAKE3)."""
    return blockkit.file_hash([blake3(data).digest()])


def stage(drive, data):
    key = str(uuid.uuid4())
    drive.ok(200, f"/api/v1/staged-uploads/{key}", "PUT", data, {"X-Blake3": blake3(data).hexdigest()})
    return key


def commit(drive, entries):
    answer = drive.ok(200, "/api/v1/commits:batch", "POST", {"commit_id": str(uuid.uuid4()), "entries": entries})
    results = answer["entries"]
    assert [result["status"] for result in results] == ["committed"] * len(entries), results
    return results


def job_rows(ctl):
    """`{content hash: (priority, status)}` of every job on the stack."""
    rows = {}
    for value in ctl.call("db-probe", query="job_queue_rows")["values"]:
        content, priority, status = value.split(":")
        rows[content] = (int(priority), status)
    return rows


def thumbnail_state(drive, content):
    states = drive.ok(200, "/api/v1/thumbnail-states", "POST", {"content_hashes": [content]})["states"]
    return states.get(content)


def wait_claimed(ctl, content, waiting_bulk):
    """Polls the job rows until bob's job has left `queued`; returns `(seconds, priority, bulk jobs that left queued
    while it still waited)`."""
    committed = time.monotonic()
    passed_over = set()
    while True:
        rows = job_rows(ctl)
        priority, status = rows[content]
        if status != "queued":
            return time.monotonic() - committed, priority, passed_over
        passed_over |= {bulk for bulk in waiting_bulk if rows[bulk][1] != "queued"}
        assert time.monotonic() - committed < CLAIM_SECONDS, f"bob's job {content} not claimed in {CLAIM_SECONDS} s"
        time.sleep(POLL_SECONDS)


def wait_ready(drive, content):
    started = time.monotonic()
    while True:
        state = thumbnail_state(drive, content)
        if state == "ready" or time.monotonic() - started > READY_SECONDS:
            return state, time.monotonic() - started
        time.sleep(POLL_SECONDS)


@pytest.fixture(scope="module")
def bulk_import(media):
    """alice's 500 photos staged, then committed with `import_hint` in batches; their content hashes."""
    source = with_orientation(media.fixture(SOURCE), 1)
    folder = media.drive.folder(media.root, "import")
    staged, contents = [], []
    for index in range(BULK_PHOTOS):
        data = mediakit.with_marker(source, f"bulk-{index:03}")
        contents.append(content_hash(data))
        staged.append({"staged_key": stage(media.drive, data), "parent_id": folder, "name": f"bulk-{index:03}.jpg",
                       "import_hint": True})
    for start in range(0, BULK_PHOTOS, COMMIT_BATCH):
        commit(media.drive, staged[start:start + COMMIT_BATCH])
    return contents


@pytest.fixture(scope="module")
def bob(stack_ctl, media):
    """A second account, signed in through an admin invite; its drive and root folder."""
    browser = Browser()
    browser.sign_in("bob", invite_token=operator_token(stack_ctl, "admin", "create"))
    drive = Drive(browser)
    return {"browser": browser, "drive": drive, "root": drive.root()}


@pytest.fixture(scope="module")
def interactive(stack_ctl, media, bulk_import, bob):
    """bob's 10 photos, one at a time while the import waits: for each, what the job rows and the routes showed."""
    source = media.fixture(SOURCE)
    seen = []
    for index, orientation in enumerate(ORIENTATIONS):
        data = mediakit.with_marker(with_orientation(source, orientation), f"interactive-{index}")
        content = content_hash(data)
        key = stage(bob["drive"], data)
        entry = {"staged_key": key, "parent_id": bob["root"], "name": f"interactive-{index}.jpg"}
        node = commit(bob["drive"], [entry])[0]["node_id"]
        rows = job_rows(stack_ctl)
        waiting_bulk = {bulk for bulk in bulk_import if rows[bulk][1] == "queued"}
        claim_seconds, priority, passed_over = wait_claimed(stack_ctl, content, waiting_bulk)
        state, ready_seconds = wait_ready(bob["drive"], content)
        thumbnail = bob["browser"].fetch(f"/api/v1/nodes/{node}/thumbnail?size=small")
        seen.append({"orientation": orientation, "content": content, "priority": priority,
                     "bulk_waiting": len(waiting_bulk), "passed_over": sorted(passed_over), "state": state,
                     "claim_seconds": round(claim_seconds, 3), "ready_seconds": round(ready_seconds, 3),
                     "thumbnail": thumbnail})
    return seen


def test_the_bulk_import_jobs_have_priority_1(stack_ctl, bulk_import):
    # Arrange
    contents = bulk_import

    # Act
    rows = job_rows(stack_ctl)

    # Assert
    priorities = {rows[content][0] for content in contents}
    assert len(contents) == BULK_PHOTOS and all(content in rows for content in contents)
    assert priorities == {1}, f"import job priorities: {priorities}"


def test_each_interactive_photo_is_ready_and_no_bulk_job_was_claimed_before_it(interactive, record_property):
    # Arrange
    seen = interactive

    # Act
    record_property("at_08_1_interactive", [{key: value for key, value in photo.items() if key != "thumbnail"}
                                            for photo in seen])

    # Assert
    for index, photo in enumerate(seen):
        assert photo["bulk_waiting"] > 0, (f"photo {index}: the import had drained before it was committed, so the "
                                           f"case proves nothing; raise BULK_PHOTOS")
        assert photo["priority"] == 0, f"photo {index}: bob's job is bulk"
        assert photo["passed_over"] == [], f"photo {index}: {len(photo['passed_over'])} import jobs claimed first"
        assert photo["state"] == "ready", f"photo {index}: {photo['state']} after {READY_SECONDS} s"


def test_each_small_thumbnail_is_a_320_px_webp_with_dimensions_swapped_for_orientations_6_and_8(interactive):
    # Arrange
    width, height = STORED
    landscape = (THUMB_EDGE, THUMB_EDGE * height // width)

    # Act
    shown = [(photo["orientation"], photo["thumbnail"][0], photo["thumbnail"][1].get("Content-Type"),
              mediakit.webp_size(photo["thumbnail"][2]) if photo["thumbnail"][0] == 200 else None)
             for photo in interactive]

    # Assert
    expected = [(orientation, 200, "image/webp", landscape[::-1] if orientation in SWAPPED else landscape)
                for orientation in ORIENTATIONS]
    assert shown == expected
