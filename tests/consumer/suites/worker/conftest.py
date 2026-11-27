"""Fixtures of the worker suite on harness H2 (09 tests.md; AZ-4384, AZ-4385, AZ-3878): the real API, queue and
PostgreSQL, the real supervisor with the H2 timings, and per case either the real decoders (RD) or FD on a lane.

Every case here runs under `tests/run.sh --profile h2` only and is skipped under any other profile."""
import os

import pytest

from fdkit import FakeDecoderLane
from jobkit import Media
from stackkit import restore_and_wait

READY_SECONDS = 90


def pytest_collection_modifyitems(config, items):
    if os.environ.get("E2E_PROFILE") == "h2":
        return
    skip = pytest.mark.skip(reason="the worker suite runs on harness H2: tests/run.sh --profile h2")
    for item in items:
        if "/suites/worker/" in str(item.path):
            item.add_marker(skip)


@pytest.fixture(scope="module")
def media(stack_ctl):
    """A fresh install with alice signed in; restored again afterwards for the next module."""
    restore_and_wait(stack_ctl)
    yield Media(stack_ctl)
    restore_and_wait(stack_ctl)


@pytest.fixture(scope="module")
def two_pairs(stack_ctl, media):
    """The second supervisor/decoder pair (AZ-4391) on the same queue, started after the module's golden reset and
    removed before the next module's."""
    stack_ctl.second_pair("up")
    yield
    stack_ctl.second_pair("down")


@pytest.fixture
def lanes(stack_ctl):
    """`take(lane, script, restart_worker=True)` puts FD on a lane; afterwards every lane gets its real decoder back and
    each supervisor whose lane was taken restarts once, ready for the next case."""
    taken = []

    def take(lane, script, restart_worker=True):
        fd = FakeDecoderLane(stack_ctl, lane)
        taken.append(fd)  # before the swap: a swap whose worker restart fails is still undone
        fd.start(script, restart_worker=restart_worker)
        return fd

    yield take
    for fd in {fd.service: fd for fd in taken}.values():  # a lane taken more than once is swapped back once
        fd.stop(restart_worker=False)
    for worker in sorted({fd.worker for fd in taken}):
        stack_ctl.restart_worker(worker)
        assert stack_ctl.wait_worker_readyz(200, READY_SECONDS, worker) == 200, \
            f"{worker} is not ready on the real decoders: {worker_state(stack_ctl, worker)}"


def worker_state(ctl, worker="worker"):
    """The worker container's state and its log tail, for a failure message: a supervisor that exited or never
    started is replaced by the next case's restart, and its log with it."""
    _, state = ctl.try_call("inspect", service=worker)
    _, logs = ctl.try_call("inspect", logs=worker)
    return f"{state.get('result', state)}; log tail: {logs.get('result', {}).get('log_tail', '')[-1500:]}"
