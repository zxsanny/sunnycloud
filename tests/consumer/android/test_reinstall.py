"""AZ-3998: a reinstalled app finds its photos on the real server, and an edited photo is a new file beside its original."""
from android.phone import PACKAGE
from android.test_automatic import SAMPLE

PHOTOS_BEFORE, VIDEO_BYTES = 200, 20 * 1024 * 1024
SENT_LIMIT_BYTES = 2 * 1024 * 1024
ALBUMS = "Camera,Other"  # the user's choice; a new install has only the default ones


def sent_bytes(phone):
    """Everything the phone has sent since it started, except to itself."""
    rows = [line.split(":", 1) for line in phone.shell("cat /proc/net/dev").splitlines() if ":" in line]
    return sum(int(numbers.split()[8]) for name, numbers in rows if name.strip() != "lo")


def test_a_reinstalled_app_sends_nothing_again_and_an_edit_is_a_new_file(session):
    phone = session.phone
    # Arrange
    phone.add_photos(PHOTOS_BEFORE, SAMPLE)
    phone.put_large_video("DCIM/Camera/VID_0001.mp4", VIDEO_BYTES)
    phone.put_photo("Pictures/Other/IMG_000007.jpg", SAMPLE.read_bytes() + b"other")
    first = session.step("run", albums=ALBUMS)
    before = session.uploaded_files()
    assert (first["outcome"], len(before)) == ("Completed", PHOTOS_BEFORE + 2), first

    # Act
    phone.adb("uninstall", PACKAGE)
    session.install()
    session.sign_in()
    session.step("manual", albums=ALBUMS)
    sent = sent_bytes(phone)
    again = session.step("run")
    sent = sent_bytes(phone) - sent
    after = session.uploaded_files()
    edited = SAMPLE.read_bytes() + b"edited"
    phone.put_photo("DCIM/Camera/IMG_000003.jpg", edited)
    last = session.step("run")
    files = session.uploaded_files()

    # Assert
    print(f"{sent} bytes sent for {len(before)} known files")
    assert (again["outcome"], again["uploaded"]) == ("Completed", str(PHOTOS_BEFORE + 2))
    assert after == before
    assert sent < SENT_LIMIT_BYTES
    assert last["outcome"] == "Completed"
    assert files == before | {"IMG_000003 (edited).jpg": files.get("IMG_000003 (edited).jpg")}
    assert session.download(files["IMG_000003 (edited).jpg"]) == edited
    assert session.download(files["IMG_000003.jpg"]) != edited
