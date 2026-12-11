"""AZ-3994: the app backs up by itself. The tests only add photos, open the app and change what the phone is connected
to; the files on the real server tell whether a backup ran."""
import time
from pathlib import Path

from android.phone import OUT

SAMPLE = Path("/results/media/photo-orientation6.jpg")
ROUNDS, PHOTOS_PER_ROUND = 10, 100
START_SECONDS = 10
QUIET_SECONDS = 20
LARGE_BYTES = 2 * 1024 ** 3
MEMORY_LIMIT_KIB = 150 * 1024


def backed_up(session, count, seconds):
    """The names on the server once there are `count`; how long that took."""
    started = time.monotonic()
    while len(names := session.uploaded_files()) < count:
        assert time.monotonic() - started < seconds, (
            f"{len(names)} of {count} files after {seconds} s\n{session.phone.background_work()}")
        time.sleep(0.3)
    return names, round(time.monotonic() - started, 1)


def put(session, name):
    session.phone.put_photo(f"DCIM/Camera/{name}", SAMPLE.read_bytes() + name.encode())


def test_new_photos_arrive_with_the_app_closed_and_a_missed_one_at_the_next_catch_up(automatic):
    phone = automatic.phone
    # Arrange
    phone.start_app()
    put(automatic, "first.jpg")
    backed_up(automatic, 1, 60)
    phone.swipe_away()

    # Act
    put(automatic, "closed.jpg")
    _, closed_seconds = backed_up(automatic, 2, 60)
    own_log = phone.shell(f"logcat -d --pid={phone.pid()}")
    put(automatic, "again.jpg")
    backed_up(automatic, 3, 60)
    automatic.step("no-photo-trigger")
    for number in range(5):
        put(automatic, f"missed-{number}.jpg")
    time.sleep(QUIET_SECONDS)
    missed = automatic.uploaded_files()
    phone.run_due_jobs(minutes=16)
    names, _ = backed_up(automatic, 8, 60)

    # Assert
    print(f"with the app closed the photo was on the server {closed_seconds} s after it was in the library")
    assert "mobile_backup" in own_log and "flutter" not in own_log.lower(), "no Flutter engine for a background run"
    assert closed_seconds <= START_SECONDS
    assert len(missed) == 3
    assert {f"missed-{number}.jpg" for number in range(5)} <= set(names)


def test_the_release_app_backs_up_in_the_background(automatic):
    phone = automatic.phone
    # Arrange: the debug app signed in; the release app takes over its data.
    phone.adb("install", "-r", str(OUT / "app-release.apk"), timeout=180)
    phone.start_app()
    put(automatic, "first.jpg")
    backed_up(automatic, 1, 60)
    phone.swipe_away()

    # Act
    put(automatic, "closed.jpg")
    names, _ = backed_up(automatic, 2, 60)

    # Assert
    assert "closed.jpg" in names


def test_the_open_app_and_the_background_make_one_file_for_each_photo(automatic):
    phone = automatic.phone
    for number in range(1, ROUNDS + 1):
        # Arrange
        phone.close_app()

        # Act: the new photos start the background run while the app opens.
        phone.add_photos(PHOTOS_PER_ROUND, SAMPLE)
        phone.start_app()
        backed_up(automatic, number * PHOTOS_PER_ROUND, 120)

    # Assert
    time.sleep(QUIET_SECONDS)
    expected = {f"IMG_{number:06}.jpg" for number in range(ROUNDS * PHOTOS_PER_ROUND)}
    assert set(automatic.uploaded_files()) == expected


def test_a_backup_waits_for_the_connection_and_the_charger_of_the_settings(automatic):
    phone = automatic.phone
    # Arrange
    put(automatic, "start.jpg")
    phone.start_app()
    backed_up(automatic, 1, 60)
    phone.close_app()

    # Act
    phone.meter_wifi()
    put(automatic, "metered.jpg")
    time.sleep(QUIET_SECONDS)
    on_metered = automatic.uploaded_files()
    automatic.step("settings", wifi="false", charging="false")
    allowed, _ = backed_up(automatic, 2, 60)
    phone.unplug()
    automatic.step("settings", wifi="false", charging="true")
    put(automatic, "unplugged.jpg")
    time.sleep(QUIET_SECONDS)
    on_battery = automatic.uploaded_files()
    phone.shell("dumpsys battery reset")
    charging, _ = backed_up(automatic, 3, 120)

    # Assert
    assert set(on_metered) == {"start.jpg"}
    assert set(allowed) == {"start.jpg", "metered.jpg"}
    assert set(on_battery) == set(allowed)
    assert "unplugged.jpg" in charging


def test_a_backup_that_did_not_reach_the_server_is_tried_again_by_itself(automatic):
    phone = automatic.phone
    # Arrange
    put(automatic, "start.jpg")
    phone.start_app()
    backed_up(automatic, 1, 60)
    phone.close_app()
    phone.cut_app_off(True)

    # Act
    put(automatic, "later.jpg")
    phone.wait_for_log("BackupWorker", "ServerUnreachable", 60)
    phone.cut_app_off(False)
    names, _ = backed_up(automatic, 2, 60)

    # Assert
    assert "later.jpg" in names


def test_a_large_video_goes_up_in_the_background_within_the_memory_limit(automatic):
    phone = automatic.phone
    # Arrange
    put(automatic, "start.jpg")
    phone.start_app()
    backed_up(automatic, 1, 60)
    phone.close_app()

    # Act
    phone.put_large_video("DCIM/Camera/large.mp4", LARGE_BYTES)
    started, samples = time.monotonic(), []
    while "large.mp4" not in automatic.uploaded_files():
        assert time.monotonic() - started < 900, "the video is not on the server after 15 minutes"
        if phone.pid():
            samples.append(phone.memory_kib())
        time.sleep(1)

    # Assert
    print(f"2 GiB in {time.monotonic() - started:.0f} s, {len(samples)} memory samples, at most {max(samples)} KiB")
    assert max(samples) <= MEMORY_LIMIT_KIB
