"""The app on a virtual phone against the real server: what exists of it today."""
from appium.webdriver.common.appiumby import AppiumBy

from android.phone import OUT, PACKAGE, kill_moments


def test_the_release_app_shows_its_first_screen(screen):
    assert screen.find_element(AppiumBy.ACCESSIBILITY_ID, "SunnyCloud").is_displayed()


def test_the_library_in_the_app_process_reaches_the_server_over_tls(phone):
    # Arrange
    phone.adb("install", "-r", str(OUT / "app-debug.apk"), timeout=180)
    phone.adb("install", "-r", str(OUT / "app-debug-androidTest.apk"), timeout=180)

    # Act
    report = phone.shell("am instrument -w -e serverUrl https://sunnycloud.test "
                         f"{PACKAGE}.test/androidx.test.runner.AndroidJUnitRunner", timeout=180)

    # Assert
    assert "\nOK (4 tests)" in report, report + phone.shell("logcat -d -b crash")


def test_the_app_starts_again_after_each_of_ten_kills(phone, record_property):
    # Arrange
    phone.start_app()

    # Act
    kills = phone.kill_at(kill_moments(seed=4003, count=10, shortest=0.2, longest=3))

    # Assert
    record_property("kills", kills)
    assert len({kill["pid"] for kill in kills}) == 10
    assert phone.memory_kib() > 0


def test_new_photos_are_in_the_media_store(phone):
    # Act
    phone.add_photos(100, "/results/media/photo-orientation6.jpg")

    # Assert
    assert phone.photo_count() == 100
