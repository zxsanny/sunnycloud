"""The data sets of the operator CLI performance cases (PT-12-1, PT-12-2; test-data.md), made through the product's own
routes on a fresh install, and the measured values of a case recorded against their targets.

DS-29 (`accounts`): alice, the first admin, signs in with the setup token; every other account is a newcomer signing
in through the mock identity provider with an invite alice creates on the admin route (`POST /api/v1/admin/invites`,
`InviteService::create_invite`, the service behind `sunnycloud admin invite create`). Each is a real sign-in with the
rows the lifecycle hooks create.

DS-11 (`tree`): the 100,000-file tree of test-data.md (`--count 100000 --size 1KiB..16KiB --depth 6`, seeded) made in
memory and committed into alice's drive: folders four wide and five deep, the files spread over the 1,024 deepest
(depth 6), each staged (`PUT /api/v1/staged-uploads/{key}`) and committed in batches of the server's
`batch_max_entries` (`POST /api/v1/commits:batch`). Every file starts with its own name, so every revision has its own
blob, and no head a sniffer would type as media."""
import os
import platform
import random
import threading
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from blake3 import blake3

from stackkit import Browser, Drive, operator_token

INVITES = "/api/v1/admin/invites"
# The web client's renewal: the refresh cookie (path-scoped to this route) buys a new session cookie (204).
RENEWAL = "/api/v1/auth/session-renewals"
SIGN_IN_WORKERS = 8
TREE_SEED = "ds-11 tree-100k v1"
TREE_FANOUT = 4
TREE_FOLDER_LEVELS = 5
FILE_MIN_BYTES = 1024
FILE_MAX_BYTES = 16 * 1024
UPLOAD_WORKERS = 16


def accounts(ctl, total):
    """DS-29 on a fresh install: alice and `total - 1` newcomers by invite. Returns alice's browser."""
    alice = Browser()
    alice.sign_in("alice", setup_token=operator_token(ctl, "admin", "setup-token"))
    admin = Drive(alice)

    def newcomer(number):
        invite = admin.ok((200, 201), INVITES, "POST", {"note": f"ds-29 {number}"})["token"]
        browser = Browser()
        browser.sign_in(f"ds29-{number:03d}", invite_token=invite)
        assert browser.signed_in(), f"newcomer {number} is not signed in"

    with ThreadPoolExecutor(SIGN_IN_WORKERS) as pool:
        list(pool.map(newcomer, range(1, total)))
    made = ctl.call("db-probe", query="account_rows")["accounts"]
    assert made == total, f"DS-29 made {made} accounts, not {total}"
    return alice


_renewal = threading.Lock()


def _ok(drive, expected, path, method="GET", body=None, headers=None):
    """`drive.ok`, but a 401 renews the browser session once and repeats the call, as the web client does: DS-11 can
    take longer than the 15 min access token on a loaded host. Renewals are taken one at a time, so parallel workers
    never send a refresh cookie another one has already rotated."""
    status, answer = drive.call(path, method, body, headers)
    if status == 401:
        with _renewal:
            renewed, detail = drive.call(RENEWAL, "POST")
        assert renewed == 204, f"POST {RENEWAL}: {renewed} {detail}"
        status, answer = drive.call(path, method, body, headers)
    assert status == expected, f"{method} {path}: {status} {answer}"
    return answer


def _folders(drive):
    """The tree's folders, level by level; returns the ids of the deepest level."""
    level = [drive.root()]
    with ThreadPoolExecutor(UPLOAD_WORKERS) as pool:
        for depth in range(1, TREE_FOLDER_LEVELS + 1):
            jobs = [(parent, f"d{depth}-{branch}") for parent in level for branch in range(TREE_FANOUT)]
            level = list(pool.map(lambda job: _ok(drive, 201, "/api/v1/nodes", "POST",
                                                  {"parent_id": job[0], "name": job[1]})["node_id"], jobs))
    return level


def _stage(drive, item):
    """One file staged under a key of its own; its commit entry."""
    parent, name, data = item
    key = str(uuid.uuid4())
    _ok(drive, 200, f"/api/v1/staged-uploads/{key}", "PUT", data, {"X-Blake3": blake3(data).hexdigest()})
    return {"staged_key": key, "parent_id": parent, "name": name}


def tree(drive, files):
    """DS-11 in the drive of `drive`'s account: `{"folders", "files", "bytes"}` committed."""
    leaves = _folders(drive)
    status, info = drive.call("/api/v1/server-info")
    assert status == 200, info
    batch = info["batch_max_entries"]
    sizes = random.Random(TREE_SEED)
    total_bytes = 0
    with ThreadPoolExecutor(UPLOAD_WORKERS) as pool:
        for first in range(0, files, batch):
            items = []
            for index in range(first, min(first + batch, files)):
                name = f"f{index:06d}.bin"
                head = f"ds-11 {name}\n".encode()
                data = head + sizes.randbytes(sizes.randint(FILE_MIN_BYTES, FILE_MAX_BYTES) - len(head))
                items.append((leaves[index % len(leaves)], name, data))
                total_bytes += len(data)
            entries = list(pool.map(lambda item: _stage(drive, item), items))
            answer = _ok(drive, 200, "/api/v1/commits:batch", "POST", {"commit_id": str(uuid.uuid4()), "entries": entries})
            refused = [entry for entry in answer["entries"] if entry["status"] != "committed"]
            assert not refused, f"batch at file {first}: {refused[:3]}"
    folders = sum(TREE_FANOUT ** depth for depth in range(1, TREE_FOLDER_LEVELS + 1))
    return {"folders": folders, "files": files, "bytes": total_bytes}


def host_line():
    """The host a measurement ran on: CPU model, logical CPUs and kernel, as the consumer container sees them (it shares
    the host's kernel and CPUs)."""
    cpuinfo = Path("/proc/cpuinfo").read_text(encoding="utf-8").splitlines()
    model = next((line.split(":", 1)[1].strip() for line in cpuinfo if line.startswith("model name")), "CPU model unknown")
    return f"host: {model}, {os.cpu_count()} logical CPUs, kernel {platform.release()}"


def verdict(value, target, fail_above):
    """PASS at or below the target, TARGET-MISSED up to the failure threshold, FAIL above it; `measured` without one."""
    if target is None:
        return "measured"
    if value <= target:
        return "PASS"
    return "TARGET-MISSED" if value <= fail_above else "FAIL"


def record_measured(record_property, case, metrics, facts=None):
    """`metrics`: `{name: (value, target, fail_above)}` (target and threshold `None` for a value with no bound). Kept in
    metrics.json `measurements` under the test's id with the host line, and printed for a failing case. The verdicts
    are a gate on REF-SRV only (environment.md, C-REF); on any other host they are information."""
    values = {name: {"value": value, "target": target, "fail_above": fail_above,
                     "verdict": verdict(value, target, fail_above)}
              for name, (value, target, fail_above) in metrics.items()}
    values.update(facts or {})
    values["host"] = host_line()
    record_property("measured", values)
    print(f"{case}: {values}")
    return values
