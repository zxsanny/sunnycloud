"""AZ-3995: the backup of a whole library that the user starts with a tap. It goes on with a notification, as the kind of
work each Android version has for it, and the automatic backup never uses that."""
import time

from android.phone import PACKAGE
from android.test_automatic import SAMPLE, backed_up, put

PHOTOS = 5_000


def test_the_large_backup_shows_its_progress_and_the_automatic_one_stays_unseen(automatic):
    phone = automatic.phone
    if phone.api() >= 33:
        phone.shell(f"pm grant {PACKAGE} android.permission.POST_NOTIFICATIONS")
    # Arrange
    phone.add_photos(PHOTOS, SAMPLE)

    # Act
    seen, kinds = [], set()
    phone.start_app()
    phone.tap("Start large backup")
    started = time.monotonic()
    while len(automatic.uploaded_files()) < PHOTOS or phone.visible_work():
        assert time.monotonic() - started < 900, (len(automatic.uploaded_files()), seen[-1:], phone.background_work())
        seen += [text for text in phone.notices() if text not in seen]
        kinds |= phone.visible_work()
        time.sleep(1)
    seconds = round(time.monotonic() - started)
    after = phone.notices()
    put(automatic, "later.jpg")
    unseen = set()
    started = time.monotonic()
    while "later.jpg" not in automatic.uploaded_files():
        assert time.monotonic() - started < 60, phone.background_work()
        unseen |= phone.visible_work() | set(phone.notices())

    # Assert
    print(f"{PHOTOS} photos in {seconds} s", seen[:2], seen[-2:], kinds)
    assert any(text.startswith("Backing up ") and text.endswith(" of 5,000") for text in seen), seen
    assert kinds == ({"user-initiated job"} if phone.api() >= 34 else {"dataSync service"})
    assert after == [] and unseen == set()
