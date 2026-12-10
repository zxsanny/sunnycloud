"""AZ-3992: the app's session against the real server and the phone's Keystore. Each step runs in a new app process
(`SessionSteps` of the instrumented tests), so what the next one finds is what was stored. The browser's part is played
by the consumer's `Browser`; the pages that start it and lead back to the app do not exist yet (OPERATOR_TODO D31)."""
import subprocess

import pytest

from android.phone import OUT, PACKAGE
from stackkit import Browser, advance_clock, operator_token, restore_and_wait

SERVER = "https://sunnycloud.test"
ACCESS_TTL_SECONDS = 900
REUSE_GRACE_SECONDS = 5
PRIVATE = f"/data/user/0/{PACKAGE}"
NOT_ALLOWED = "Backup is not allowed"
# The local transport rejects a package that has zero bytes to copy. Without the app's extraction rules the same backup
# copies its data (checked once with such a build, AZ-3992).
NOTHING_TO_SEND = "Transport rejected package because it wasn't able to process it at the time"


class Session:
    """The signed-in phone and every token it has had."""

    def __init__(self, phone, ctl):
        self.phone, self.ctl, self.secrets = phone, ctl, set()

    def command(self, step):
        return (f"am instrument -r -w -e step {step} -e serverUrl {SERVER} "
                f"-e class {PACKAGE}.SessionSteps {PACKAGE}.test/androidx.test.runner.AndroidJUnitRunner")

    def keep(self, lines):
        """The values of the step's report; a step that failed has none."""
        values = dict(line.split(": ", 1)[1].split("=", 1) for line in lines
                      if line.startswith("INSTRUMENTATION_STATUS: ") and "=" in line)
        self.secrets |= {values[name] for name in ("access", "refresh") if values.get(name, "none") != "none"}
        return values

    def step(self, name):
        lines = self.phone.shell(self.command(name), timeout=120).splitlines()
        values = self.keep(lines)
        assert "outcome" in values or name.startswith("refresh-killed"), "\n".join(lines)
        return values

    def sign_in(self):
        Browser().sign_in("alice", setup_token=operator_token(self.ctl, "admin", "setup-token"))
        running = subprocess.Popen(["adb", "shell", self.command("sign-in")], stdin=subprocess.DEVNULL,
                                   stdout=subprocess.PIPE, text=True)
        try:
            lines = []
            while not {"state", "challenge"} <= (asked := self.keep(lines)).keys():
                line = running.stdout.readline()
                assert line, "the sign-in step ended early:\n" + "\n".join(lines)
                lines.append(line.rstrip())
            location = Browser().sign_in("alice", client_kind="android", return_to="/", code_challenge=asked["challenge"])
            self.code = location.split("code=", 1)[1].split("&", 1)[0]
            self.secrets.add(self.code)
            for state in ("foreign", asked["state"], asked["state"]):
                self.come_back(state)
            rest, _ = running.communicate(timeout=90)
        finally:
            running.kill()
        return self.keep(rest.splitlines())

    def come_back(self, state):
        self.phone.shell("am start -W -a android.intent.action.VIEW -c android.intent.category.BROWSABLE "
                         f"-d 'sunnycloud://auth?code={self.code}&state={state}'")

    def found(self, where):
        """The secrets that occur in a file or folder of the phone."""
        return {secret for secret in self.secrets
                if self.phone.shell(f"grep -rlF -- '{secret}' {where} 2>/dev/null || true").strip()}


@pytest.fixture
def session(phone, stack_ctl):
    restore_and_wait(stack_ctl)
    phone.adb("install", "-r", str(OUT / "app-debug.apk"), timeout=180)
    phone.adb("install", "-r", str(OUT / "app-debug-androidTest.apk"), timeout=180)
    phone.shell("logcat -G 16M; logcat -c")
    signed_in = Session(phone, stack_ctl)
    signed_in.tokens = signed_in.sign_in()
    yield signed_in
    restore_and_wait(stack_ctl)


def test_tokens_are_renewed_in_a_run_survive_a_kill_and_a_refused_one_signs_out(session):
    # Arrange
    first = session.tokens
    advance_clock(session.ctl, ACCESS_TTL_SECONDS + 1)

    # Act
    run = session.step("run")
    session.step("refresh-killed-before-the-store")
    after_kill = session.step("refresh")
    session.step("refresh-killed-before-the-store")
    advance_clock(session.ctl, REUSE_GRACE_SECONDS + 1)
    too_late = session.step("refresh")
    end = session.step("state")

    # Assert
    assert first["outcome"] == "signed in"
    assert run["outcome"] == "Completed"
    assert after_kill["outcome"] == "ok"
    assert len({first["refresh"], run["refresh"], after_kill["refresh"]}) == 3, "a rotation did not reach the vault"
    assert too_late["outcome"] == "TokenRejected"
    assert end["refresh"] == "none"


def test_tokens_are_in_no_log_file_or_backup_and_a_sign_out_without_a_network_removes_them(session):
    # Arrange
    phone = session.phone
    advance_clock(session.ctl, ACCESS_TTL_SECONDS + 1)
    session.step("run")
    stored = phone.shell(f"stat -c %s {PRIVATE}/no_backup/session").strip()

    # Act
    in_files = session.found(f"{PRIVATE} /data/user_de/0/{PACKAGE} /data/media/0")
    phone.shell("logcat -d -b all > /data/local/tmp/log.txt")
    in_log = session.found("/data/local/tmp/log.txt") - {session.code}
    code_in_log = phone.shell(f"grep -F -- '{session.code}' /data/local/tmp/log.txt || true").splitlines()
    processes = {line.split()[2] for line in code_in_log}
    system = phone.shell("pidof system_server").strip()
    cloud, transfer = back_up(phone, device_transfer=False), back_up(phone, device_transfer=True)
    phone.shell("svc wifi disable; svc data disable")
    signed_out = session.step("sign-out")

    # Assert
    assert int(stored) > 0 and len(session.secrets) == 5
    assert (in_files, in_log) == (set(), set())
    # Android 11 itself logs the whole address when it opens the app. The code is single-use and needs the verifier.
    assert processes == ({system} if phone.api() == 30 else set()), code_in_log
    assert cloud == NOT_ALLOWED
    assert transfer == (NOTHING_TO_SEND if phone.api() >= 31 else NOT_ALLOWED)
    assert (signed_out["outcome"], signed_out["refresh"]) == ("ok", "none")
    assert "No such file" in phone.shell(f"ls {PRIVATE}/no_backup/session 2>&1 || true")


def back_up(phone, device_transfer):
    """What Android's local transport says to a backup of the app, as a cloud backup or as a transfer to a new phone.
    From Android 12 a transfer ignores `allowBackup="false"` and only the extraction rules keep the data out."""
    phone.shell("bmgr enable true && bmgr transport com.android.localtransport/.LocalTransport")
    phone.shell(f"settings put secure backup_local_transport_parameters 'is_device_transfer={str(device_transfer).lower()}'")
    answer = phone.shell(f"bmgr backupnow {PACKAGE}", timeout=180)
    result = [line.split(" with result: ")[1] for line in answer.splitlines() if line.startswith(f"Package {PACKAGE} ")]
    assert len(result) == 1, answer
    return result[0].strip()
