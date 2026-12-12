"""AZ-3993: the phone's real photo library, as the app may see it, backed up to the real server."""
from pathlib import Path

import pytest

from android.phone import PACKAGE, PHOTOS

SAMPLE = Path("/results/media/photo-orientation6.jpg")
ALL_PHOTOS = ("READ_MEDIA_IMAGES", "READ_MEDIA_VIDEO")


def permit(phone, verb, *permissions):
    for permission in permissions:
        phone.shell(f"pm {verb} {PACKAGE} android.permission.{permission}")


def degrees(*values):
    return b"".join(value.to_bytes(4, "big") + (1).to_bytes(4, "big") for value in values)


LATITUDE = degrees(50, 27, 0)


def with_location(tail):
    """The sample photo with Exif GPS data (50° 27' N, 30° 31' E) and its own tail."""
    def entry(tag, kind, count, value):
        return tag.to_bytes(2, "big") + kind.to_bytes(2, "big") + count.to_bytes(4, "big") + value

    ifd0 = (1).to_bytes(2, "big") + entry(0x8825, 4, 1, (26).to_bytes(4, "big")) + bytes(4)
    gps = (4).to_bytes(2, "big") + entry(1, 2, 2, b"N\0\0\0") + entry(2, 5, 3, (80).to_bytes(4, "big")) \
        + entry(3, 2, 2, b"E\0\0\0") + entry(4, 5, 3, (104).to_bytes(4, "big")) + bytes(4)
    exif = b"Exif\0\0MM\0*\0\0\0\x08" + ifd0 + gps + LATITUDE + degrees(30, 31, 0)
    plain = SAMPLE.read_bytes()
    return plain[:2] + b"\xff\xe1" + (len(exif) + 2).to_bytes(2, "big") + exif + plain[2:] + tail


def test_only_the_shared_photos_are_backed_up_and_newly_shared_older_ones_follow(session):
    phone = session.phone
    if phone.api() < 34:
        pytest.skip("selected photos exist from Android 14")
    # Arrange
    phone.add_photos(300, SAMPLE)
    phone.put_photo("Pictures/Other/picked.jpg", SAMPLE.read_bytes() + b"picked")
    oldest_first = phone.photo_ids("_id > 0")
    permit(phone, "revoke", *ALL_PHOTOS)
    permit(phone, "grant", "READ_MEDIA_VISUAL_USER_SELECTED")
    phone.share_photos(oldest_first[-20:])

    # Act
    first = session.step("run")
    after_first = set(session.uploaded_files())
    phone.share_photos(oldest_first[:10])
    second = session.step("run")
    permit(phone, "revoke", "READ_MEDIA_VISUAL_USER_SELECTED")
    denied = session.step("run")
    after_denied = len(session.uploaded_files())
    permit(phone, "grant", *ALL_PHOTOS)
    full = session.step("run")

    # Assert
    def seen(report):
        return report["outcome"], report["level"], report["visible"], report["uploaded"], report["visible_now"]

    # A picked photo is backed up whatever its album (D35); with full access only the camera and the screenshots are
    # listed, and the picked one stays counted.
    assert "picked.jpg" in after_first
    assert seen(first) == ("Completed", "LIMITED", "20", "20", "20")
    assert seen(second) == ("Completed", "LIMITED", "30", "30", "30")
    assert seen(denied)[:4] == ("Paused", "DENIED", "30", "30")
    assert after_denied == 30
    assert seen(full) == ("Completed", "FULL", "301", "301", "300")
    assert len(session.uploaded_files()) == 301


def test_final_photos_of_the_default_albums_arrive_unchanged_and_without_the_permission_lose_their_place(session):
    phone = session.phone
    # Arrange
    original = with_location(b"1")
    place = phone.put_photo("DCIM/Camera/place.jpg", original)
    trashed = phone.put_photo("DCIM/Camera/trashed.jpg", SAMPLE.read_bytes() + b"2")
    pending = phone.put_photo("DCIM/Camera/pending.jpg", SAMPLE.read_bytes() + b"3")
    phone.put_photo("Pictures/Screenshots/screen.jpg", SAMPLE.read_bytes() + b"4")
    other = phone.put_photo("Pictures/Other/other.jpg", SAMPLE.read_bytes() + b"5")
    phone.put_photo("DCIM/100ANDRO/maker.jpg", SAMPLE.read_bytes() + b"7")
    phone.set_photo(trashed, "is_trashed", 1)
    phone.set_photo(pending, "is_pending", 1)

    # Act
    first = session.step("run")
    early = session.uploaded_files()
    assert set(early) == {"place.jpg", "screen.jpg", "maker.jpg"}, (first["outcome"], early, phone.background_work())
    held_back = session.step("open", photos=f"{trashed},{pending},{other}")["outcome"]
    phone.set_photo(trashed, "is_trashed", 0)
    phone.set_photo(pending, "is_pending", 0)
    second = session.step("run")
    late = session.uploaded_files()
    stored = session.download(early["place.jpg"])
    permit(phone, "revoke", "ACCESS_MEDIA_LOCATION")
    phone.put_photo("DCIM/Camera/place2.jpg", with_location(b"6"))
    third = session.step("run")
    redacted = session.download(session.uploaded_files()["place2.jpg"])
    phone.shell(f"rm {PHOTOS}/place.jpg")
    deleted = session.step("open", photos=place)["outcome"]

    # Assert
    assert [report["outcome"] for report in (first, second, third)] == ["Completed"] * 3
    assert set(late) == {"place.jpg", "screen.jpg", "maker.jpg", "trashed.jpg", "pending.jpg"}
    assert held_back == "NotFound,NotFound,NotFound" and deleted == "NotFound"
    assert stored == original
    assert (first["redacted"], third["redacted"]) == ("false", "true")
    assert len(redacted) == len(original) and LATITUDE not in redacted
