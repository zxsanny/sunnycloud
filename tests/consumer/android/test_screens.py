"""AZ-3999: the screens of the signed-in app, over the real core and the real photo library."""
import re

import pytest

from android.phone import PACKAGE
from android.test_photos import ALL_PHOTOS, SAMPLE, permit


def test_limited_access_shows_the_shared_photos_only_and_a_tap_opens_the_picker(automatic):
    phone = automatic.phone
    if phone.api() < 34:
        pytest.skip("selected photos exist from Android 14")
    # Arrange
    permit(phone, "revoke", *ALL_PHOTOS)
    permit(phone, "grant", "READ_MEDIA_VISUAL_USER_SELECTED")
    phone.add_photos(300, SAMPLE)
    photos = phone.photo_ids("_id > 0")
    phone.share_photos(photos[:20])

    # Act
    phone.start_app()
    phone.see("20 photos visible, tap to allow more")
    total_shown = phone.place_of("300")
    phone.tap("20 photos visible, tap to allow more")
    phone._until(lambda: phone.front_app() != PACKAGE, 30, "the photo picker")
    phone.share_photos(photos[20:30])
    phone.shell("input keyevent BACK")

    # Assert
    phone.see("30 photos visible, tap to allow more")
    assert total_shown is None
    assert len(automatic.uploaded_files()) == 30


def test_the_count_on_the_screen_moves_while_the_backup_goes_on(automatic):
    phone = automatic.phone
    phone.add_photos(1_500, SAMPLE)
    phone.start_app()

    # Act
    seen = set()
    while len(seen) < 3:
        shown = " ".join(phone.elements())
        assert "Up to date" not in shown, seen
        seen |= set(re.findall(r"([\d,]+) of [\d,]+", shown))

    # Assert
    assert len(seen) == 3


def test_a_changed_setting_survives_a_kill_and_the_account_is_named(automatic):
    phone = automatic.phone
    phone.start_app()
    phone.see("Last backup")
    phone.tap("Settings")
    phone.see("Alice")
    before = phone.is_on("Only while charging")

    # Act
    phone.tap("Only while charging")
    phone._until(lambda: phone.is_on("Only while charging"), 20, "the switch on")
    phone.kill_at([0])
    phone.tap("Settings")
    phone.see("Only while charging")

    # Assert
    assert not before and phone.is_on("Only while charging")
    assert phone.is_on("Wi-Fi only")


def test_a_left_out_album_is_named_and_once_ticked_is_backed_up_and_stays_chosen(automatic):
    phone = automatic.phone
    phone.put_photo("Pictures/WhatsApp/chat.jpg", SAMPLE.read_bytes() + b"chat")
    phone.start_app()

    # Act
    phone.tap("Not backed up: WhatsApp")
    phone.tap("WhatsApp")
    phone._until(lambda: "chat.jpg" in automatic.uploaded_files(), 120, "the photo of the added album on the server")
    phone.kill_at([0])
    phone.tap("Settings")

    # Assert
    phone.see("Camera, Screenshots, WhatsApp")
