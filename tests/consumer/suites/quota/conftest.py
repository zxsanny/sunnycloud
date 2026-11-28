"""Fixtures of the quota acceptance suite (AZ-3772): alice on a fresh install, the golden snapshot restored again
afterwards for the next case."""
import pytest

from quotacases import Alice
from stackkit import restore_and_wait


@pytest.fixture
def alice(stack_ctl):
    """alice signed in on a fresh install (no other account); restored again afterwards."""
    restore_and_wait(stack_ctl)
    yield Alice(stack_ctl)
    restore_and_wait(stack_ctl)
