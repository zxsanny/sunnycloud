import pytest

from android.phone import Phone
from android.session import Session
from stackkit import restore_and_wait


@pytest.fixture(scope="session", autouse=True)
def last_emulator():
    yield
    Phone.stop()


@pytest.fixture
def phone():
    """The phone back at its clean snapshot: no state passes from one test to the next."""
    device = Phone()
    device.reset()
    return device


@pytest.fixture
def automatic(phone, stack_ctl):
    """The debug app signed in on the phone, with access to every photo. It backs up by itself."""
    restore_and_wait(stack_ctl)
    phone.shell("logcat -G 16M; logcat -c")
    signed_in = Session(phone, stack_ctl)
    signed_in.install()
    signed_in.tokens = signed_in.sign_in()
    yield signed_in
    restore_and_wait(stack_ctl)


@pytest.fixture
def session(automatic):
    """The same app with its automatic backup off: it runs only when a step of the test says so."""
    automatic.step("manual")
    return automatic
