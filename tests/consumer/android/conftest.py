import pytest
from appium import webdriver
from appium.options.android import UiAutomator2Options

from android.phone import ACTIVITY, PACKAGE, Phone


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
