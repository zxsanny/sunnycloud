import pytest
from appium import webdriver
from appium.options.android import UiAutomator2Options

from android.phone import ACTIVITY, OUT, PACKAGE, Phone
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
def screen(phone):
    """The started app, driven through Appium."""
    options = UiAutomator2Options().load_capabilities({
        "appPackage": PACKAGE, "appActivity": ACTIVITY.split("/")[1], "noReset": True, "newCommandTimeout": 300,
    })
    driver = webdriver.Remote("http://127.0.0.1:4723", options=options)
    driver.implicitly_wait(20)
    yield driver
    driver.quit()


@pytest.fixture
def automatic(phone, stack_ctl):
    """The debug app signed in on the phone, with access to every photo. It backs up by itself."""
    restore_and_wait(stack_ctl)
    phone.adb("install", "-r", str(OUT / "app-debug.apk"), timeout=180)
    phone.adb("install", "-r", str(OUT / "app-debug-androidTest.apk"), timeout=180)
    phone.shell("logcat -G 16M; logcat -c")
    for permission in phone.photo_permissions():
        phone.shell(f"pm grant {PACKAGE} android.permission.{permission}")
    signed_in = Session(phone, stack_ctl)
    signed_in.tokens = signed_in.sign_in()
    yield signed_in
    restore_and_wait(stack_ctl)


@pytest.fixture
def session(automatic):
    """The same app with its automatic backup off: it runs only when a step of the test says so."""
    automatic.step("manual")
    return automatic
