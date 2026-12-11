"""AZ-4612: the sign-in through the phone's own browser, the pages of the web app and back into the app."""
import pytest

from android.phone import PACKAGE
from android.session import SERVER, Session
from stackkit import Browser, idp_user, operator_token, restore_and_wait

# What the styles of the web app need (Tailwind CSS 4).
OLDEST_CHROME = 111


@pytest.fixture
def app(phone, stack_ctl):
    """The debug app on a phone that is not signed in; the server knows alice only."""
    if phone.chrome_version() < OLDEST_CHROME:
        pytest.skip(f"this Android image has no Chrome of version {OLDEST_CHROME} or newer")
    restore_and_wait(stack_ctl)
    Browser().sign_in("alice", setup_token=operator_token(stack_ctl, "admin", "setup-token"))
    phone.prepare_browser()
    signed_out = Session(phone, stack_ctl)
    signed_out.install()
    yield signed_out
    idp_user("alice")
    restore_and_wait(stack_ctl)


def test_the_phones_browser_signs_the_app_in_after_a_refusal_and_beside_a_web_session(app):
    phone = app.phone
    phone.start_app()

    # Act: a refused account, and back to the app
    idp_user("bob")
    phone.start_sign_in(SERVER)
    phone.tap("Continue with")
    phone.see("This account is not invited.")
    phone.tap("Back to the app")
    phone.wait_for_log("SignInTap", "SignInCancelled", 20)

    # Act: the browser gets a session of its own, then signs the app in
    idp_user("alice")
    phone.shell(f"am start -a android.intent.action.VIEW -d {SERVER}/login com.android.chrome")
    phone.tap("Continue with")
    phone.see("New folder")
    phone.start_app()
    phone.start_sign_in(SERVER)
    phone.tap("Continue with")
    phone.wait_for_log("SignInTap", "signed in", 60)
    front = phone.shell("dumpsys activity activities | grep -E 'mResumedActivity|topResumedActivity|ResumedActivity:'")
    own_log = phone.shell(f"logcat -d --pid $(pidof {PACKAGE})")

    # Assert
    state = app.step("state")
    assert state["refresh"] != "none"
    assert f"{PACKAGE}/.MainActivity" in front, front
    assert "code=" not in own_log
