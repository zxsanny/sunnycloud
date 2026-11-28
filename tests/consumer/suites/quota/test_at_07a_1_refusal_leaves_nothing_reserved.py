"""AT-07a-1 (AZ-3772 AC-5; AC-39, quota side) on the stack: a refused upload leaves nothing reserved. alice, whose
limit the operator CLI sets to 200 GiB, opens 100 upload sessions that each declare 50 GiB (16 at a time), reads her
own quota, and aborts every session she got.

At most min(per-account session cap, room / 50 GiB) starts succeed, where the room is the limit minus `used`, and the
rest are refused HTTP 507 `quota_exceeded` (the quota binds before the cap: 4 sessions against the default cap of 8).
The cap's default is an open owner gap (G-R9), so the case reads the value the api runs with: e2e-ctl `inspect
{"settings": "api"}` gives `SUNNYCLOUD_MAX_OPEN_SESSIONS`, and when the stack leaves it unset the product default of
`sc_config` (`max_open_sessions`, 8) applies. A cap below the quota's room would make the rest `session_cap_exceeded`
(409); the case expects that code then.

Each accepted session creates its blob file at the start, preallocated to the declared size while `blob_preallocate`
is on (its default), and 04 refuses a file that would leave less than the floor free. The case reads the blob volume's
free space and floor from `doctor --pre-flight` before it starts: on a volume without room for every accepted session
above the floor it is NOT-RUN(C-LARGE) (environment.md: `blobs-large`, 200 GiB and more), never a pass, because the
refusals would then be `free_space_floor` and say nothing about the quota.
"""
import uuid
from concurrent.futures import ThreadPoolExecutor

from e2e_report import skip_not_run
from quotacases import api_setting, blob_volume_space, set_quota

GIB = 1024 ** 3
LIMIT = 200 * GIB
DECLARED = 50 * GIB
SESSIONS = 100
IN_FLIGHT = 16
# Product defaults (src/shared/config/src/table.rs) of the settings the stack may leave unset.
SESSION_CAP_DEFAULT = "8"
PREALLOCATE_DEFAULT = "true"
# A blob file is its declared size plus a 64-byte header and a 16-byte tag per 64 KiB chunk: under 0.1% more.
FILE_ROOM = DECLARED + DECLARED // 1000


def start(alice, index):
    """`(status, body)` of one `POST /api/v1/uploads` declaring 50 GiB."""
    return alice.media.drive.call("/api/v1/uploads", "POST", {
        "parent_id": alice.media.root, "name": f"at-07a-1-{index}.bin", "declared_size": DECLARED,
        "client_key": str(uuid.uuid4())})


def needed_room(accepted, preallocate):
    """The free bytes the blob volume needs above its floor for `accepted` sessions: each preallocated file keeps its
    room; without preallocation each start only checks that one file would fit."""
    return accepted * FILE_ROOM if preallocate else FILE_ROOM


def test_at_07a_1_sessions_beyond_the_quota_are_refused_507_and_nothing_stays_reserved(stack_ctl, alice):
    # Arrange
    cap = int(api_setting(stack_ctl, "SUNNYCLOUD_MAX_OPEN_SESSIONS", SESSION_CAP_DEFAULT))
    preallocate = api_setting(stack_ctl, "SUNNYCLOUD_BLOB_PREALLOCATE", PREALLOCATE_DEFAULT) in ("true", "on")
    set_quota(stack_ctl, alice.id, "200GiB")
    before = alice.quota()
    room = (before["effective_limit"] - before["used"]) // DECLARED
    expected = min(cap, room)
    refusal = (507, "quota_exceeded") if room <= cap else (409, "session_cap_exceeded")
    free, floor = blob_volume_space(stack_ctl)
    needed = needed_room(expected, preallocate) + floor
    if free < needed:
        skip_not_run("C-LARGE", f"{expected} sessions of 50 GiB need {needed} bytes free on the blob volume "
                                f"(floor {floor}, preallocate {preallocate}); it has {free}")

    # Act
    with ThreadPoolExecutor(IN_FLIGHT) as pool:
        answers = list(pool.map(lambda index: start(alice, index), range(SESSIONS)))
    during = alice.quota()
    accepted = [body["upload_id"] for status, body in answers if status == 200]
    aborts = [alice.media.drive.call(f"/api/v1/uploads/{upload_id}", "DELETE")[0] for upload_id in accepted]
    after = alice.quota()

    # Assert
    assert (before["limit_bytes"], before["used"], before["reserved"]) == (LIMIT, 0, 0), before
    refused = [(status, body.get("code") if isinstance(body, dict) else body)
               for status, body in answers if status != 200]
    assert len(accepted) == expected, (len(accepted), sorted(set(refused)))
    assert all(body["outcome"] == "session" for status, body in answers if status == 200)
    assert len(refused) == SESSIONS - expected
    assert set(refused) == {refusal}, sorted(set(refused))
    assert (during["used"], during["reserved"]) == (0, expected * DECLARED), during
    assert aborts == [204] * len(accepted), aborts
    assert (after["used"], after["reserved"]) == (0, 0), after
