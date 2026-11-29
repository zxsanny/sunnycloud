"""Fixtures of the edge suite (AZ-4021): the release Caddyfile in front of the stack, seen from client-net."""
import pytest

from stackkit import Browser, Drive, operator_token, restore_and_wait


@pytest.fixture(scope="module")
def owner(stack_ctl):
    """A signed-in first admin on an install restored from the golden snapshot: `(browser, drive, root folder id)`.
    The install is restored again after the module, for the next suite."""
    restore_and_wait(stack_ctl)
    browser = Browser()
    browser.sign_in("alice", setup_token=operator_token(stack_ctl, "admin", "setup-token"))
    drive = Drive(browser)
    yield browser, drive, drive.root()
    restore_and_wait(stack_ctl)
