"""The virtual phone of profile android-emu: adb, media, kills, memory and traffic. Every command has a time limit, so a
hung emulator fails the test that meets it."""
import io
import os
import random
import re
import shutil
import sqlite3
import subprocess
import tarfile
import time
from contextlib import closing
from html import unescape
from pathlib import Path

PACKAGE = "org.sunnycloud.backup"
ACTIVITY = f"{PACKAGE}/.MainActivity"
OUT = Path(os.environ.get("E2E_RESULTS_DIR", "/results")) / "android"
PHOTOS = "/sdcard/DCIM/Camera"
MEDIA_URI = "content://media/external/images/media"
PCAP_HEADER_BYTES = 24
USER_CERTIFICATES = "/data/misc/user/0/cacerts-added"
TRUST_WARNING = "Certificate added on this phone"


def kill_moments(seed, count, shortest, longest):
    """Seconds to wait before each kill; the same seed gives the same moments."""
    source = random.Random(seed)
    return [source.uniform(shortest, longest) for _ in range(count)]


class Phone:
    emulator = None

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
        """Back to the snapshot `clean`: the release app installed and never started, no photos. In a new emulator: one
        that runs already crashes now and then when it loads a snapshot."""
        self.stop()
        Phone.emulator = subprocess.Popen(["bash", "/app/android/emulator.sh", "-snapshot", "clean"])
        self.adb("wait-for-device", timeout=120)
        # The network comes back a few seconds after the rest of the phone.
        self._until(lambda: "1 received" in self.shell("ping -c 1 -W 1 sunnycloud.test 2>&1 || true"), 60,
                    "the server seen from the phone after the reset")

    @staticmethod
    def stop():
        if Phone.emulator:
            Phone.emulator.terminate()
            Phone.emulator.wait(60)
            Phone.emulator = None

    @staticmethod
    def _until(condition, seconds, what):
        deadline = time.monotonic() + seconds
        while not condition():
            assert time.monotonic() < deadline, f"not within {seconds} s: {what}"
            time.sleep(0.2)

    def start_app(self):
        self.shell(f"am start -W -n {ACTIVITY}")
        self._until(self.pid, 20, "the app process")

    def sign_in_at(self, server, warned=True):
        """The address typed on the sign-in screen of the open app, and the tap on its button. The stack's certificate
        is one the user added (run-in-container.sh), so with `warned` the first tap stops at the warning about it and
        a second one goes on; once the warning was shown for that address, one tap goes on."""
        self.tap("android.widget.EditText")
        self.shell(f"input keyevent MOVE_END; input keyevent {'DEL ' * 60}; input text '{server}'")
        if not self.place_of("Sign in anyway"):
            self.tap("Sign in with browser")
            if not warned:
                return
            self.see(TRUST_WARNING)
        self.tap("Sign in anyway")

    def remove_user_certificates(self):
        """What removing them in the settings does: the files go, and every app hears that its trust store changed."""
        self.shell(f"rm -f {USER_CERTIFICATES}/*; am broadcast -a android.security.action.TRUST_STORE_CHANGED")

    def front_app(self):
        """The package of the screen the user sees."""
        resumed = self.shell("dumpsys activity activities | grep -E 'mResumedActivity|topResumedActivity|ResumedActivity:'")
        return re.search(r" u0 ([\w.]+)/", resumed).group(1)

    def wait_for_front(self, package, seconds=30):
        self._until(lambda: self.front_app() == package, seconds, f"{package} in front, not {self.front_app()}")

    def chrome_version(self):
        """The main version of the phone's Chrome; 0 when there is none."""
        found = re.search(r"versionName=(\d+)", self.shell("dumpsys package com.android.chrome | grep versionName || true"))
        return int(found.group(1)) if found else 0

    def prepare_browser(self):
        """Chrome without its welcome pages and without its question about notifications."""
        if self.api() >= 33:
            self.shell("pm grant com.android.chrome android.permission.POST_NOTIFICATIONS")
        self.shell("echo 'chrome --disable-fre --no-first-run --no-default-browser-check' > /data/local/tmp/chrome-command-line "
                   "&& am set-debug-app --persistent com.android.chrome")

    def elements(self):
        """The elements on the screen, in any app, as uiautomator describes them."""
        answer = self.shell("rm -f /data/local/tmp/screen.xml; uiautomator dump /data/local/tmp/screen.xml 2>&1 || true", timeout=90)
        found = re.findall(r"<node [^>]*>", self.shell("cat /data/local/tmp/screen.xml || true"))
        texts = [value for node in found for value in re.findall(r' (?:text|content-desc)="([^"]+)"', node)]
        self.last_screen = texts or answer
        return found

    @staticmethod
    def shows(node, text):
        values = re.findall(r' (?:text|content-desc|class)="([^"]*)"', node)
        return any(text in unescape(value) for value in values)

    def place_of(self, text):
        """The middle of the element that shows `text` or is of that class; None when there is none."""
        for node in self.elements():
            if self.shows(node, text):
                left, top, right, bottom = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', node).groups())
                if right > left and bottom > top:
                    return (left + right) // 2, (top + bottom) // 2
        return None

    def is_on(self, switch):
        return any(self.shows(node, switch) and 'checked="true"' in node for node in self.elements())

    def see(self, text, seconds=60):
        deadline = time.monotonic() + seconds
        while not (place := self.place_of(text)):
            assert time.monotonic() < deadline, f"not within {seconds} s: '{text}' on the screen, which shows {self.last_screen}"
        return place

    def tap(self, text):
        x, y = self.see(text)
        self.shell(f"input tap {x} {y}")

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

    def close_app(self):
        """The app in the background and its process gone, as when Android needs the memory. Its jobs stay."""
        self.shell("input keyevent HOME")
        self._until(lambda: not self.shell(f"am kill {PACKAGE}; sleep 1; pidof {PACKAGE} || true").strip(), 60,
                    "the end of the app process")

    def swipe_away(self):
        """The user removes the open app from the recent apps, which ends its process."""
        self.shell("input keyevent HOME; sleep 1")
        task = re.search(rf"taskId=(\d+): {PACKAGE}", self.shell("am stack list"))
        assert task, "the app has no task to swipe away"
        self.shell(f"am stack remove {task[1]}")
        self._until(lambda: not self.pid(), 20, "the end of the app process")

    def use_another_app(self):
        """The user opens another app and leaves it. While nothing happens on a phone, Android 14 can leave a job waiting
        that is ready (15 minutes seen)."""
        self.shell("am start -W -a android.settings.SETTINGS > /dev/null; input keyevent HOME")

    def run_due_jobs(self, minutes):
        """The phone's clock moved on by `minutes`, and the app's waiting jobs that are due by then started."""
        self.shell(f"date @$(( $(date +%s) + {minutes * 60} ))")
        space = "-n androidx.work.systemjobscheduler" if self.api() >= 34 else ""
        listed = self.shell(f"dumpsys jobscheduler {PACKAGE}")
        for job in set(re.findall(rf"JOB #u0a\d+/(\d+): .*{PACKAGE}/androidx", listed)):
            self.shell(f"cmd jobscheduler run -f {space} {PACKAGE} {job}")

    def wait_for_log(self, tag, text, seconds):
        self._until(lambda: text in self.shell(f"logcat -d -s {tag}"), seconds, f"'{text}' in the log of {tag}")

    def background_work(self):
        """The app's jobs, their last starts and stops, and what WorkManager and the app logged: why nothing happened."""
        # Android 11 lists the jobs of every app, whatever package is asked for.
        jobs = (f"awk '/JOB #/ {{ own = /{PACKAGE}/ }} /START:|STOP:/ {{ if (/{PACKAGE}/) print; next }} "
                "own && /JOB #|constraints:|Ready:/'")
        log = f"/(WM-|Backup(Work|App)|mobile_backup)|ActivityManager.*{PACKAGE}"
        return self.shell(f"date; dumpsys jobscheduler {PACKAGE} | {jobs} | cut -c1-200; "
                          f"logcat -d -v time | grep -E '{log}' | cut -c1-220 | tail -n 120")

    def notices(self):
        """The texts of the app's notifications that are shown now."""
        records = self.shell("dumpsys notification --noredact").split("NotificationRecord(")[1:]
        return [text for record in records if f"pkg={PACKAGE} " in record
                for text in re.findall(r"android\.text=String \((.*)\)", record)]

    def visible_work(self):
        """The kinds of work of the app that Android lets run on because the user sees them."""
        services = self.shell(f"dumpsys activity services {PACKAGE}")
        jobs = self.shell(f"dumpsys jobscheduler {PACKAGE}")
        running = jobs.partition("Active jobs:")[2].partition("Idle contexts")[0]  # after that come the finished ones
        kinds = {"dataSync service"} if "isForeground=true" in services else set()
        return kinds | ({"user-initiated job"} if f"{PACKAGE}/.LargeBackupJob" in running else set())

    def meter_wifi(self):
        """The Wi-Fi becomes a metered one, like a hotspot. The command answers 255 also when it worked."""
        self.shell("cmd netpolicy set metered-network AndroidWifi true || true")
        unmetered = "dumpsys connectivity | grep 'NetworkAgentInfo.*Transports: WIFI' | grep -c NOT_METERED || true"
        connected = "dumpsys connectivity | grep -c 'NetworkAgentInfo.*Transports: WIFI' || true"
        self._until(lambda: self.shell(unmetered).strip() == "0" != self.shell(connected).strip(), 30, "a metered Wi-Fi")

    def cut_app_off(self, cut):
        """Every connection of the app is refused, while the phone itself stays online."""
        uid = self.shell(f"stat -c %u /data/data/{PACKAGE}").strip()
        for tables in ("iptables", "ip6tables"):
            self.shell(f"{tables} -w {'-I' if cut else '-D'} OUTPUT -m owner --uid-owner {uid} -j REJECT")

    def unplug(self):
        """On battery until `dumpsys battery reset`. `unplug` alone leaves the battery reported as charging."""
        self.shell("dumpsys battery unplug; dumpsys battery set status 3")

    def put_photo(self, path, data):
        """One photo at `path` under /sdcard, as a camera or another app leaves it; its MediaStore id."""
        local = OUT / "one-photo.jpg"
        local.write_bytes(data)
        self.shell(f"mkdir -p '/sdcard/{Path(path).parent}'")
        self.adb("push", str(local), f"/sdcard/{path}")
        local.unlink()
        self.shell(f"content call --uri content://media --method scan_file --arg '/storage/emulated/0/{path}'")
        return self.photo_ids(f"_display_name='{Path(path).name}'")[0]

    def put_large_video(self, path, size):
        """A video of `size` random bytes, made on the phone; only its name makes it a video, once it is complete."""
        video = f"/sdcard/{path}"
        self.shell(f"mkdir -p '{Path(video).parent}' && head -c {size} /dev/urandom > '{video}.part' && mv '{video}.part' '{video}'",
                   timeout=600)
        self.shell(f"content call --uri content://media --method scan_file --arg '/storage/emulated/0/{path}'", timeout=600)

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

    def kill_and_read_checkpoint(self):
        """`kill -9` of the app, and the rows of its checkpoint as the kill left them, before Android starts it again."""
        found = f"/data/data/{PACKAGE}/files/backup"
        self.shell(f"rm -rf /data/local/tmp/left; mkdir /data/local/tmp/left; kill -9 {self.pid()}; "
                   f"cp {found}/*.db* /data/local/tmp/left")
        left = OUT / "left"
        shutil.rmtree(left, ignore_errors=True)
        self.adb("pull", "/data/local/tmp/left", str(left), timeout=300)
        [file] = left.glob("*.db")
        with closing(sqlite3.connect(file)) as checkpoint:
            rows = checkpoint.execute("SELECT asset_id, content_hash, state, revision_id FROM asset").fetchall()
        shutil.rmtree(left)
        return {asset: (content_hash, state, revision) for asset, content_hash, state, revision in rows}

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

    def captured(self, packets):
        """How many packets of the last capture match the tcpdump filter."""
        return len(self.shell(f"tcpdump -nn -r /data/local/tmp/capture.pcap '{packets}' 2>/dev/null").splitlines())
