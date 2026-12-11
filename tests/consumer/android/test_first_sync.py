"""AZ-3995, on demand: the first backup of a whole library survives ten kills (AC-3) within its memory (AC-4), and how
fast it is (AC-5). `E2E_ANDROID_LIBRARY=50000 tests/run.sh --profile android-emu`; about 11 GB on the phone."""
import os
import time

from android.phone import OUT, kill_moments
from android.test_automatic import MEMORY_LIMIT_KIB, SAMPLE
from e2e_report import skip_not_run

PHOTOS = int(os.environ.get("E2E_ANDROID_LIBRARY") or 0)
AT_ONCE, KILLS = 2_500, 10
MEMORY_EVERY_SECONDS = 10
SETTLED_SECONDS = 600
# After every third kill Android waits longer before it starts a job again: about 2 minutes after ten.
RESTART_SECONDS = 600
TREND_LIMIT_KIB_PER_HOUR = 10 * 1024


def trend(samples):
    """KiB per hour, the slope of the least-squares line."""
    middle = sum(at for at, _ in samples) / len(samples)
    mean = sum(kib for _, kib in samples) / len(samples)
    spread = sum((at - middle) ** 2 for at, _ in samples)
    return sum((at - middle) * (kib - mean) for at, kib in samples) / spread * 3600


def goes_on(phone, killed):
    """The work runs in a new process. The app is not opened for it, but the phone is in use."""
    phone.use_another_app()
    return phone.pid() not in ("", killed) and phone.visible_work()


def done(phone):
    """How many photos the notification says are backed up."""
    texts = [text for text in phone.notices() if text.startswith("Backing up ")]
    return int(texts[0].split()[2].replace(",", "")) if texts else 0


def test_the_first_backup_of_a_library_survives_ten_kills_within_its_memory(session):
    if not PHOTOS:
        skip_not_run("ON-DEMAND", "takes hours; set E2E_ANDROID_LIBRARY, for example to 50000")
    phone = session.phone
    if phone.api() >= 33:
        phone.shell("pm grant org.sunnycloud.backup android.permission.POST_NOTIFICATIONS")
    # Arrange
    for start in range(0, PHOTOS, AT_ONCE):
        phone.add_photos(min(AT_ONCE, PHOTOS - start), SAMPLE)
    phone.start_app()
    phone.start_large_backup()
    phone.shell("input keyevent HOME")

    # Act: killed at random points of the library; Android starts the work again, the app is not opened.
    kills, samples = [], []
    points = sorted(int(PHOTOS * share) for share in kill_moments(seed=3995, count=KILLS, shortest=0.02, longest=0.95))
    started = time.monotonic()
    process_started, last, moved = started, 0, started
    while phone.visible_work() or not last:
        now = time.monotonic()
        if count := done(phone):
            if count != last:
                last, moved = count, now
        assert now - moved < SETTLED_SECONDS, f"nothing happens at {last} of {PHOTOS}\n{phone.background_work()}"
        if len(kills) < KILLS and last >= points[len(kills)]:
            pid = phone.pid()
            kills.append(phone.kill_and_read_checkpoint())
            print(f"kill {len(kills)} at {last} after {now - started:.0f} s")
            phone._until(lambda: goes_on(phone, pid), RESTART_SECONDS, "the work after the kill")
            process_started, moved = time.monotonic(), time.monotonic()
        elif phone.pid():
            samples.append((len(kills), now, now - process_started, phone.memory_kib()))
        time.sleep(max(0.0, MEMORY_EVERY_SECONDS - (time.monotonic() - now)))
    seconds = time.monotonic() - started
    (OUT / "first-sync-memory.csv").write_text("kills,at,process_age,pss_kib\n" + "".join(
        f"{number},{at - started:.0f},{age:.0f},{kib}\n" for number, at, age, kib in samples))
    left = phone.kill_and_read_checkpoint()
    session.web.sign_in("alice")  # the browser's session of the start has expired
    files = session.uploaded_files()

    # Assert
    longest = max(range(KILLS + 1), key=lambda number: sum(sample[0] == number for sample in samples))
    steady = [(at, kib) for number, at, age, kib in samples if number == longest and age > 60]
    # The core hashes one photo at a time and stores each hash at once, so a kill costs at most the one in progress.
    stored = [{asset: row[0] for asset, row in rows.items() if row[0]} for rows in kills]
    lost = sum(later.get(asset) != known for rows, later in zip(stored, [*stored[1:], {a: r[0] for a, r in left.items()}])
               for asset, known in rows.items())
    hashed_again = lost + len(kills)
    # AC-52 limits a background run. The first process also has the open app, with the Dart VM of a debug build.
    opened = max(kib for number, _, _, kib in samples if not number)
    peak = max(kib for number, _, _, kib in samples if number)
    megabytes = PHOTOS * SAMPLE.stat().st_size / 1e6
    print(f"{PHOTOS} photos, {megabytes:.0f} MB in {seconds:.0f} s: {megabytes / seconds:.1f} MB/s; peak {peak} KiB, with the app open "
          f"{opened} KiB, "
          f"{trend(steady) if len(steady) > 2 else 0:.0f} KiB/h over {len(steady)} samples; stored hashes lost {lost}")
    assert len(kills) == KILLS
    assert hashed_again <= PHOTOS / 100
    assert len(files) == PHOTOS and all(state == "uploaded" and revision for _, state, revision in left.values())
    assert peak <= MEMORY_LIMIT_KIB
    assert len(steady) > 2 and trend(steady) < TREND_LIMIT_KIB_PER_HOUR
