"""The virtual phone of profile android-emu: adb, media, kills, memory and traffic. Every command has a time limit, so a
hung emulator fails the test that meets it."""
import io
import os
import random
import subprocess
import tarfile
import time
from pathlib import Path

PACKAGE = "org.sunnycloud.backup"
ACTIVITY = f"{PACKAGE}/.MainActivity"
OUT = Path(os.environ.get("E2E_RESULTS_DIR", "/results")) / "android"
PHOTOS = "/sdcard/DCIM/Camera"
MEDIA_URI = "content://media/external/images/media"
PCAP_HEADER_BYTES = 24


def kill_moments(seed, count, shortest, longest):
    """Seconds to wait before each kill; the same seed gives the same moments."""
    source = random.Random(seed)
    return [source.uniform(shortest, longest) for _ in range(count)]


class Phone:
    def adb(self, *args, timeout=60):
        done = subprocess.run(["adb", *args], capture_output=True, text=True, timeout=timeout, stdin=subprocess.DEVNULL)
        assert done.returncode == 0, f"adb {args}: exit {done.returncode}: {done.stdout}{done.stderr}"
        return done.stdout

    def shell(self, command, timeout=60):
        return self.adb("shell", command, timeout=timeout)

    def api(self):
        return int(self.shell("getprop ro.build.version.sdk"))

    def photo_permissions(self):
        """What the app asks for, for access to the whole library with locations."""
        kinds = ["READ_MEDIA_IMAGES", "READ_MEDIA_VIDEO"] if self.api() >= 33 else ["READ_EXTERNAL_STORAGE"]
        return [*kinds, "ACCESS_MEDIA_LOCATION"]

    def reset(self):
        """Back to the snapshot `clean`: the release app installed and never started, no photos."""
        self._emulator("avd", "snapshot", "load", "clean")
        self.adb("wait-for-device")
        # The network comes back a few seconds after the rest of the phone.
        self._until(lambda: "1 received" in self.shell("ping -c 1 -W 1 sunnycloud.test 2>&1 || true"), 60,
                    "the server seen from the phone after the reset")

    @staticmethod
    def _until(condition, seconds, what):
        deadline = time.monotonic() + seconds
        while not condition():
            assert time.monotonic() < deadline, f"not within {seconds} s: {what}"
            time.sleep(0.2)

    def start_app(self):
        self.shell(f"am start -W -n {ACTIVITY}")
        self._until(self.pid, 20, "the app process")

    def pid(self):
        return self.shell(f"pidof {PACKAGE} || true").strip()

    def kill_at(self, moments):
        """Kills the app like a crash at each moment and starts it again; one record per kill."""
        kills = []
        for wait in moments:
            time.sleep(wait)
            pid = self.pid()
            assert pid, "the app was not running before the kill"
            self.shell(f"kill -9 {pid}")
            kills.append({"at": time.time(), "pid": pid})
            self._until(lambda: self.pid() != pid, 10, f"the end of process {pid}")
            self.start_app()
        return kills

    def add_photos(self, count, sample):
        """`count` distinct photos (the sample JPEG, each with its own tail) in the camera folder, seen by MediaStore."""
        before, body, pack = self.photo_count(), Path(sample).read_bytes(), OUT / "photos.tar"
        with tarfile.open(pack, "w") as tar:
            for number in range(count):
                entry = tarfile.TarInfo(f"IMG_{before + number:06}.jpg")
                data = body + (before + number).to_bytes(8, "big")
                entry.size, entry.mtime = len(data), int(time.time())
                tar.addfile(entry, io.BytesIO(data))
        self.adb("push", str(pack), "/data/local/tmp/photos.tar", timeout=900)
        pack.unlink()
        self.shell(f"mkdir -p {PHOTOS} && tar -xf /data/local/tmp/photos.tar -C {PHOTOS} && rm /data/local/tmp/photos.tar",
                   timeout=900)
        self.shell("content call --uri content://media --method scan_volume --arg external_primary", timeout=1800)

    def put_photo(self, path, data):
        """One photo at `path` under /sdcard, as a camera or another app leaves it; its MediaStore id."""
        local = OUT / "one-photo.jpg"
        local.write_bytes(data)
        self.shell(f"mkdir -p '/sdcard/{Path(path).parent}'")
        self.adb("push", str(local), f"/sdcard/{path}")
        local.unlink()
        self.shell(f"content call --uri content://media --method scan_file --arg '/storage/emulated/0/{path}'")
        return self.photo_ids(f"_display_name='{Path(path).name}'")[0]

    def photo_ids(self, where):
        rows = self.shell(f'content query --uri {MEDIA_URI} --projection _id --where "{where}"', timeout=300)
        return [int(line.split("_id=")[1]) for line in rows.splitlines() if line.startswith("Row:")]

    def share_photos(self, photo_ids):
        """The user's pick in the system's photo picker (Android 14), through the call the picker makes itself. Never
        write into the provider's database: the shell's sqlite3 deletes the write-ahead log the provider has open."""
        picked = r"content\://media/picker/0/com.android.providers.media.photopicker/media"
        for photo_id in photo_ids:
            answer = self.shell("content call --uri content://media --method grant_media_read_for_package "
                                f"--extra 'uri:s:{picked}/{photo_id}' --extra android.intent.extra.PACKAGE_NAME:s:{PACKAGE} 2>&1")
            assert answer.strip() == "Result: null", answer

    def set_photo(self, photo_id, column, value):
        """Changes a flag of a photo the way its owner app does, for example `is_trashed`."""
        self.shell(f"content update --uri {MEDIA_URI}/{photo_id} --bind {column}:i:{value}")

    def photo_count(self):
        rows = self.shell(f"content query --uri {MEDIA_URI} --projection _id", timeout=300)
        return sum(line.startswith("Row:") for line in rows.splitlines())

    def memory_kib(self):
        """The app's total PSS."""
        for line in self.shell(f"dumpsys meminfo {PACKAGE}").splitlines():
            if line.strip().startswith("TOTAL PSS:"):
                return int(line.split()[2])
        raise AssertionError("dumpsys meminfo has no TOTAL PSS line: is the app running?")

    def sample_memory(self, seconds, every):
        started, samples = time.monotonic(), []
        while (elapsed := time.monotonic() - started) < seconds:
            samples.append((round(elapsed, 1), self.memory_kib()))
            time.sleep(max(0.0, every - (time.monotonic() - started - elapsed)))
        return samples

    def start_capture(self):
        """Records every packet of the phone until `stop_capture`. On the phone: the emulator's own capture stays empty,
        because the guest's Wi-Fi does not pass it."""
        self.shell("rm -f /data/local/tmp/capture.pcap; "
                   "nohup tcpdump -i any -U -w /data/local/tmp/capture.pcap >/dev/null 2>&1 &")
        self._until(lambda: self.shell("stat -c %s /data/local/tmp/capture.pcap 2>/dev/null || echo 0").strip() != "0",
                    10, "the start of the capture")

    def stop_capture(self, name):
        """Ends the recording and returns the pcap file; one without a packet is an error, not a quiet network."""
        self.shell("pkill -INT tcpdump; while pidof tcpdump; do sleep 0.1; done")
        self.adb("pull", "/data/local/tmp/capture.pcap", str(OUT / name), timeout=300)
        assert (OUT / name).stat().st_size > PCAP_HEADER_BYTES, "the capture holds no packet"
        return OUT / name

    def _emulator(self, *command):
        """A command of the emulator console; adb exits 0 for a refused one too."""
        answer = self.adb("emu", *command, timeout=120)
        assert answer.strip().endswith("OK"), f"{command}: {answer}"
